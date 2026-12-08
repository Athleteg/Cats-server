use actix_web::{HttpResponse, http};

pub(crate) async fn home() -> HttpResponse {
    HttpResponse::Ok()
        .content_type(http::header::ContentType::html())
        .body(include_str!("home.html"))
}
