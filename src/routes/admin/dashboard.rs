use crate::{authorisation, http::csrf};
use actix_web::{HttpResponse, http, web};

pub(crate) const LOGOUT_CSRF_SCOPE: &str = "admin.logout";

#[tracing::instrument(name = "Getting admin dashboard", skip_all)]
pub(crate) async fn dashboard_get(
    admin: web::ReqData<authorisation::AuthorisedAdmin>,
    csrf: web::Data<csrf::Csrf>,
) -> HttpResponse {
    let csrf_token = csrf.issue(csrf::CsrfSubject::from_admin(&admin), LOGOUT_CSRF_SCOPE);
    HttpResponse::Ok()
        .content_type(http::header::ContentType::html())
        .body(html(admin.username(), &csrf_token))
}

fn html(username: &str, csrf_token: &str) -> String {
    let username = html_escape::encode_text(username);
    let csrf_token = html_escape::encode_double_quoted_attribute(csrf_token);
    format!(
        r#"<!DOCTYPE html>
        <html lang="en">
            <head>
                <meta http-equiv="content-type" content="text/html; charset=utf-8">
                <title>Admin dashboard</title>
            </head>
            <body>
                <p>Welcome {username}!</p>
                <p>Available actions:</p>
                <ol>
                    <li><a href="/admin/announcements">Create the publication</a></li>
                    <li><a href="/admin/password">Change password</a></li>
                    <li>
                        <form name="logoutForm" action="/admin/logout" method="post">
                            <input type="hidden" name="csrf_token" value="{csrf_token}">
                            <input type="submit" value="Logout">
                        </form>
                    </li>
                </ol>
            </body>
        </html>"#
    )
}
