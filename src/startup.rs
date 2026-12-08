use super::{config, database, http, routes};
use actix_web::{App, HttpServer, dev, middleware, web};
use secrecy::{ExposeSecret, SecretString};
use sqlx::PgPool;
use std::net;

const ANNOUNCEMENT_FORM_LIMIT: usize = 8 * 1024 * 1024;

pub struct Application {
    address: net::SocketAddr,
    pg_pool: PgPool,
    server: dev::Server,
}

impl Application {
    pub async fn build(config: config::ApiConfig) -> Result<Self, std::io::Error> {
        let config::ApiConfig {
            app: app_config,
            database: database_config,
            ..
        } = config;
        let listener = net::TcpListener::bind(app_config.socket_addr())?;

        let addr_with_os_port = listener.local_addr()?;
        tracing::info!(address = %addr_with_os_port, "HTTP listener bound");

        let pg_pool = database::create_db_pool_and_connect(&database_config)
            .await
            .map_err(|e| std::io::Error::other(format!("failed to connect to PostgreSQL: {e}")))?;

        // Logs only; never blocks startup.
        database::check_connection_budget(&pg_pool, database_config.pool_settings()).await;

        let app_csrf_key = http::csrf::Csrf::from_master_key(
            app_config.app_csrf_secret_key().expose_secret().as_bytes(),
        )
        .map_err(|e| std::io::Error::other(format!("invalid APP_CSRF_SECRET_KEY: {e}")))?;

        let server = run(
            app_config.app_session_secret_key(),
            app_csrf_key,
            listener,
            pg_pool.clone(),
        )?;
        Ok(Self {
            address: addr_with_os_port,
            pg_pool,
            server,
        })
    }
}

impl Application {
    pub fn address(&self) -> &net::SocketAddr {
        &self.address
    }

    pub fn pg_pool(&self) -> PgPool {
        self.pg_pool.clone()
    }

    pub async fn run_until_stopped(self) -> std::io::Result<()> {
        self.server.await
    }
}

fn run(
    app_session_secret_key: &SecretString,
    app_csrf_key: http::csrf::Csrf,
    listener: net::TcpListener,
    pg_pool: PgPool,
) -> Result<dev::Server, std::io::Error> {
    let pg_pool: web::Data<sqlx::Pool<sqlx::Postgres>> = web::Data::new(pg_pool);
    let app_session_secret_key =
        actix_web::cookie::Key::from(app_session_secret_key.expose_secret().as_bytes());
    let app_csrf = web::Data::new(app_csrf_key);

    let server = HttpServer::new(move || {
        App::new()
            .wrap(http::security_headers::baseline())
            .wrap(http::middleware::session_middleware(
                &app_session_secret_key,
            ))
            .wrap(tracing_actix_web::TracingLogger::default())
            .app_data(pg_pool.clone())
            .app_data(app_csrf.clone())
            .route("/", web::get().to(routes::home::home))
            .route("health/live", web::get().to(routes::health::liveness_check))
            .route(
                "health/ready",
                web::get().to(routes::health::readiness_check),
            )
            .route("auth/register", web::post().to(routes::auth::register))
            .service(
                web::resource("auth/register/confirm")
                    .wrap(http::security_headers::no_store())
                    .route(web::get().to(routes::register_confirm::confirm_new_user_registration)),
            )
            .service(
                web::scope("admin")
                    .wrap(http::security_headers::admin())
                    .route("/login", web::get().to(routes::admin::login_form))
                    .route("/login", web::post().to(routes::admin::login))
                    .service(
                        web::scope("")
                            .wrap(middleware::from_fn(
                                http::middleware::require_admin_middleware,
                            ))
                            .route("/logout", web::post().to(routes::admin::logout))
                            .route("/dashboard", web::get().to(routes::admin::dashboard_get))
                            .route(
                                "/password",
                                web::get().to(routes::admin::change_password_form),
                            )
                            .route("/password", web::post().to(routes::admin::change_password))
                            .service(
                                web::scope("/announcements")
                                    .app_data(
                                        web::FormConfig::default().limit(ANNOUNCEMENT_FORM_LIMIT),
                                    )
                                    .route(
                                        "",
                                        web::get()
                                            .to(routes::admin::announcements::list_announcements),
                                    )
                                    .route(
                                        "/drafts",
                                        web::post().to(routes::admin::announcements::create_draft),
                                    )
                                    .route(
                                        "/{announcement_id}",
                                        web::get()
                                            .to(routes::admin::announcements::get_announcement),
                                    )
                                    .route(
                                        "/{announcement_id}/edit",
                                        web::post().to(routes::admin::announcements::edit_draft),
                                    )
                                    .route(
                                        "/{announcement_id}/publish",
                                        web::post().to(routes::admin::announcements::publish_draft),
                                    )
                                    .route(
                                        "/{announcement_id}/delete",
                                        web::post().to(routes::admin::announcements::delete_draft),
                                    ),
                            ),
                    ),
            )
    })
    .listen(listener)?
    .run();
    Ok(server)
}
