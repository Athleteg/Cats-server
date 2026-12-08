use super::flash::PasswordFlash;
use crate::{
    authorisation,
    http::{csrf, flash},
    session::Session,
};
use actix_web::{HttpResponse, http, web};

pub(crate) async fn change_password_form(
    admin: web::ReqData<authorisation::AuthorisedAdmin>,
    csrf: web::Data<csrf::Csrf>,
    session: Session,
) -> HttpResponse {
    let token = csrf.issue(csrf::CsrfSubject::from_admin(&admin), super::CSRF_SCOPE);
    HttpResponse::Ok()
        .content_type(http::header::ContentType::html())
        .body(html(
            &flash::take_html::<PasswordFlash>(&session),
            &html_escape::encode_double_quoted_attribute(&token),
        ))
}

fn html(flash_html: &str, csrf_token: &str) -> String {
    format!(
        r#"
        <!DOCTYPE html>
        <html lang="en">
            <head>
                <meta http-equiv="content-type" content="text/html; charset=utf-8">
                <title>Change Password</title>
            </head>
            <body>
                {flash_html}
                <form action="/admin/password" method="post">
                    <label>Current password
                        <input
                        type="password"
                        placeholder="Enter current password"
                        name="current_password"
                        >
                    </label>
                    <br>
                    <label>New password
                        <input
                        type="password"
                        placeholder="Enter new password"
                        name="new_password"
                        >
                    </label>
                    <br>
                    <label>Confirm new password
                        <input
                        type="password"
                        placeholder="Type the new password again"
                        name="repeat_new_password"
                        >
                    </label>
                    <br>
                    <button type="submit">Change password</button>
                    
                    <input type="hidden" name="csrf_token" value="{csrf_token}">
                </form>
                <p><a href="/admin/dashboard">&lt;- Back</a></p>
            </body>
        </html>
        "#
    )
}
