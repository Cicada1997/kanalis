use protocol::{ ClientPacket, ServerPacket, UserId, User };

use crate::result::Result;
use crate::intercom::{ ServerChannel, ClientChannel, Request };
use crate::packet_handling::{ get_server_data, send_server_data, send_messages_before };
use crate::db::Message;

use std::env;
use std::sync::Arc;
use std::collections::HashMap;
use tokio::task::JoinHandle;
use tokio::sync::RwLock;
use anyhow::{ anyhow, Context };
use sqlx::postgres::PgPoolOptions;


pub struct Server {
    channel: ServerChannel,
    serverports: Vec<JoinHandle<()>>,
    active_users: Arc<RwLock<HashMap<UserId, tokio::sync::mpsc::Sender<ServerPacket>>>>,
}

impl Server {
    #[must_use]
    pub fn new() -> Self {
        let channel = ServerChannel::new();
        let serverports = Vec::new();
        let active_users = Arc::new(RwLock::new(HashMap::new()));
        Self { channel, serverports, active_users }
    }

    #[must_use]
    pub fn add_port<P>(mut self) -> Self
    where
        P: ServerPort + Send + 'static,
    {
        let client_channel = self.channel.subscribe();
        let port = match P::new(client_channel) {
            Ok(port) => port,
            Err(e) => {
                eprintln!("Unable to initialize port {}: {}", P::name(), e);
                return self;
            }
        };

        println!("Starting port {}", P::name());
        let handle = tokio::spawn(async move {
            let _ = port
                .listen()
                .await
                .inspect_err(|e| eprintln!("Unable to start port {}: {}", P::name(), e));
            });

        self.serverports.push(handle);

        self
    }

    /// # Errors
    ///
    /// Dramatic exits are returned as errors.
    #[warn(clippy::too_many_lines)]
    pub async fn serve(mut self) -> Result<()> {
        let database_url = env::var("DATABASE_URL")
            .context("environment variable 'DATABASE_URL' is not defined.")?;

        let pool = PgPoolOptions::new()
            .connect(&database_url).await?;

        if self.serverports.is_empty() {
            return Err(anyhow!("No ports listening for clients, exiting..."));
        }

        let (err_tx, mut err_receiver) = tokio::sync::mpsc::channel(128);

        loop {
            tokio::select! {
                request = self.channel.recv() => {

                    let Some(request) = request else { continue };

                    match request {
                        Request::Disconnected { user } => {
                            self.active_users.write().await.remove(&user.user_id);
                            println!("User Disconnected: {}", user.username);
                        }

                        Request::Connected { reply_tx, user } => {
                            self.active_users.write().await.insert(user.user_id, reply_tx.clone());
                            {
                                let pool     = pool.clone();
                                let reply_tx = reply_tx.clone();
                                let err_tx   = err_tx.clone();
                                tokio::spawn(async move {
                                    if let Err(e) = send_server_data(pool, reply_tx, &user).await {
                                        let _ = err_tx.send(e).await;
                                    }
                                });
                            }
                        }

                        Request::External { packet, user } => {
                            match packet {
                                ClientPacket::Message { channel_id, content, .. } => {
                                    let msg = sqlx::query_as!(
                                        Message,
                                        r#"
                                            INSERT INTO messages (author_id, channel_id, content)
                                            VALUES ($1, $2, $3)
                                            RETURNING *
                                        "#,
                                        user.user_id,
                                        channel_id,
                                        content
                                    )
                                    .fetch_one(&pool)
                                    .await?;

                                    let server_packet = msg.to_response( User { name: user.username.clone() });
                                    self.channel.send(server_packet);
                                }

                                ClientPacket::RemoveMessage { id } => {
                                    let pool = pool.clone();
                                    let res = sqlx::query_scalar!(
                                        r#"
                                            DELETE FROM messages AS msg
                                            WHERE msg.id = $1
                                            AND msg.author_id = $2
                                            RETURNING msg.id
                                        "#,
                                        id,
                                        user.user_id,
                                    )
                                    .fetch_one(&pool);

                                    if let Ok(id) = res.await {
                                        self.broadcast_active(ServerPacket::RemoveMessage { id }).await;
                                    }
                                }


                                ClientPacket::GetChannelMessages { channel_id, offset }  => {
                                    // TODO: implement cache
                                    let pool = pool.clone();
                                    let active_users = self.active_users.clone();
                                    tokio::spawn(async move {
                                        if let Some(reply_tx) = active_users.read().await.get(&user.user_id) {
                                            send_messages_before(pool, reply_tx.clone(), channel_id, offset, &user).await;
                                        } else {
                                            eprintln!("Unable to find user channel in active_users: {user:?}");
                                        }
                                    });
                                }

                                // ClientPacket::Disconnected => {
                                //     self.active_users.write().await.remove(&user.user_id);
                                //     println!("User Disconnected: {}", user.username);
                                // }

                                // ClientPacket::DeleteChannel { channel_id } => {
                                //     if !user.admin {
                                //         continue;
                                //     }
                                //
                                //     let mut tx = pool.begin().await?;
                                //
                                //     sqlx::query!("DELETE FROM messages WHERE channel_id = $1", channel_id)
                                //         .execute(&mut *tx)
                                //         .await?;
                                //
                                //     sqlx::query!("DELETE FROM channel_members WHERE channel_id = $1", channel_id)
                                //         .execute(&mut *tx)
                                //         .await?;
                                //
                                //     sqlx::query!("DELETE FROM channels WHERE id = $1", channel_id)
                                //         .execute(&mut *tx)
                                //         .await?;
                                //
                                //     tx.commit().await?;
                                // }

                                ClientPacket::CreateChannel { name, private } => {
                                    if !user.admin {
                                        continue;
                                    }

                                    // TODO: handle name conflicts

                                    sqlx::query!(
                                        "
                                            INSERT INTO channels (name, private)
                                            VALUES ($1, $2)
                                            ON CONFLICT (name) DO NOTHING
                                        ",
                                        name,
                                        private,
                                    )
                                    .execute(&pool)
                                    .await?;
                                    for (user_id, user_tx) in self.active_users.read().await.iter() {
                                        let pool = pool.clone();
                                        let user_tx = user_tx.clone();
                                        let user_id = user_id.clone();
                                        tokio::spawn(async move {
                                            if let Ok(packet) = get_server_data(pool, user_id).await {
                                                if let Err(e) = user_tx.send(packet).await {
                                                    eprintln!("failed to broadcast serverdata to client: {e:?}");
                                                }
                                            }
                                        });
                                    }
                                }

                                ClientPacket::AuthToken(_) => { }
                            }

                        }

                    }
                }
                err = err_receiver.recv() => {

                    if let Some(err) = err {
                        eprintln!("A critical error occured on a dispatched thread: {err}");
                        return Err(err);
                    }
                }
            }
        }
    }

    pub async fn broadcast_active(&mut self, packet: ServerPacket) {
        for (user_id, user_tx) in self.active_users.read().await.iter() {
            let user_tx = user_tx.clone();
            let packet = packet.clone();
            let user_id = user_id.clone();
            tokio::spawn(async move {
                if let Err(e) = user_tx.send(packet.clone()).await {
                    eprintln!("failed to broadcast to client(user_id: {user_id}): {e:?}\npacket: {packet:?}");
                }
            });
        }

    }
}

impl Default for Server {
    fn default() -> Self {
        Self::new()
    }
}

pub trait ServerPort {
    /// # Errors
    ///
    /// Often returns `Err` when the function is not able to get neccessary environment variables and
    /// more.
    fn new(client_channel: ClientChannel) -> Result<Self> where Self: Sized;
    fn listen(&self) -> impl std::future::Future<Output = Result<()>> + Send;
    fn name() -> String;
}
