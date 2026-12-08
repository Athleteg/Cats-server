use actix_web::HttpResponse;

/// Liveness probe: confirms the HTTP server and Tokio runtime are responsive.
pub(crate) async fn liveness_check() -> HttpResponse {
    HttpResponse::Ok().finish()
}
