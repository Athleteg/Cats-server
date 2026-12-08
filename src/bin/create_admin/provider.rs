use super::create_admin_error::CreateAdminError;
use secrecy::{ExposeSecret, SecretString};
use std::io::Write;
use cats::{
    common,
    config::{self, FromEnv},
    database, domain,
};

pub(super) async fn build() -> Result<(), CreateAdminError> {
    // Least privilege: database only.
    let config = config::DatabaseConfig::from_env().map_err(CreateAdminError::Config)?;
    let pg_pool = database::create_db_pool_and_connect(&config.database)
        .await
        .map_err(CreateAdminError::Connect)?;

    run(&pg_pool).await?;
    pg_pool.close().await;
    Ok(())
}

async fn run(pg_pool: &sqlx::PgPool) -> Result<(), CreateAdminError> {
    let username = prompt_username()?;
    let password = prompt_password()?;

    let password_hash =
        tokio::task::spawn_blocking(move || common::hash_password(password.into_secret()))
            .await
            .map_err(CreateAdminError::SpawnBlocking)?
            .map_err(CreateAdminError::Hash)?;

    create_admin_user(pg_pool, &username, password_hash)
        .await
        .map_err(CreateAdminError::Insert)?;

    println!(
        "Administrator '{}' created successfully.",
        username.as_str()
    );

    Ok(())
}

fn prompt_username() -> Result<domain::UserName, CreateAdminError> {
    print!("Admin username: ");
    std::io::stdout().flush().map_err(CreateAdminError::Input)?;

    let mut buffer = String::new();
    std::io::stdin()
        .read_line(&mut buffer)
        .map_err(CreateAdminError::Input)?;

    let username =
        domain::UserName::parse(&buffer).map_err(CreateAdminError::UsernameValidation)?;
    Ok(username)
}

fn prompt_password() -> Result<domain::UserNewPassword, CreateAdminError> {
    let input = SecretString::from(
        rpassword::prompt_password("Admin password: ").map_err(CreateAdminError::Input)?,
    );
    let repeat_input = SecretString::from(
        rpassword::prompt_password("Repeat admin password: ").map_err(CreateAdminError::Input)?,
    );

    if input.expose_secret() != repeat_input.expose_secret() {
        Err(CreateAdminError::PasswordsNotMatched)
    } else {
        let validated_input =
            domain::UserNewPassword::parse(input).map_err(CreateAdminError::PasswordValidation)?;
        Ok(validated_input)
    }
}

async fn create_admin_user(
    pg_pool: &sqlx::PgPool,
    username: &domain::UserName,
    password_hash: SecretString,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"
        INSERT into admin_users (username, password_hash)
        VALUES ($1, $2)
        "#,
        username.as_str(),
        password_hash.expose_secret()
    )
    .execute(pg_pool)
    .await?;

    Ok(())
}
