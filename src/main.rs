use cats::config::FromEnv;
use cats::{common, config, startup};

static ENV_FILTER_DEFAULT: &str =
    "info,cats=debug,actix_web=info,actix_server=info,actix_http=warn,mio=warn,sqlx=error";

#[tokio::main]
async fn main() -> std::io::Result<()> {
    common::init_subscriber(ENV_FILTER_DEFAULT);
    let config = config::ApiConfig::from_env().map_err(|e| std::io::Error::other(e.to_string()))?;
    startup::Application::build(config)
        .await?
        .run_until_stopped()
        .await?;
    Ok(())
}
