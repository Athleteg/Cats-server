use super::flash::LoginFlash;
use crate::{http::flash, session::Session};
use actix_web::{HttpResponse, http};

pub(crate) async fn login_form(session: Session) -> HttpResponse {
    HttpResponse::Ok()
        .content_type(http::header::ContentType::html())
        .body(html(&flash::take_html::<LoginFlash>(&session)))
}

/// `flash_html` is pre-escaped by `http::flash`; embed as-is.
fn html(flash_html: &str) -> String {
    format!(
        r#"
        <!DOCTYPE html>
        <html lang="en">
            <head>
                <meta http-equiv="content-type" content="text/html; charset=utf-8">
                <title>Login</title>
            </head>
            <body>
                {flash_html}
                <form action="/admin/login" method="post">
                    <label>Username
                        <input type="text" placeholder="Enter Username" name="username">
                    </label>
                    <label>Password
                        <input type="password" placeholder="Enter Password" name="password">
                    </label>
                    <button type="submit">Login</button>
                </form>
            </body>
        </html>
        "#
    )
}
