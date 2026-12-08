mod create_admin_error;
mod provider;

use create_admin_error::CreateAdminError;

#[tokio::main]
async fn main() -> Result<(), CreateAdminError> {
    provider::build().await
}
