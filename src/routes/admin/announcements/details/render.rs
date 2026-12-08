use super::super::domain::Announcement;

#[allow(clippy::too_many_arguments)]
pub(super) fn details_page(
    announcement: &Announcement,
    flash_html: &str,
    idempotency_edit_key: String,
    idempotency_publish_key: String,
    idempotency_delete_key: String,
    csrf_edit_key: String,
    csrf_publish_key: String,
    csrf_delete_key: String,
) -> String {
    let title = html_escape::encode_text(&announcement.title);
    let title_attribute = html_escape::encode_double_quoted_attribute(&announcement.title);
    let text_content = html_escape::encode_text(&announcement.text_content);
    let html_content = html_escape::encode_text(&announcement.html_content);

    let created_at = announcement.created_at.to_rfc3339();
    let updated_at = announcement.updated_at.to_rfc3339();

    let actions = if announcement.published_at.is_none() {
        format!(
            r#"
            <h2>Edit draft</h2>

            <form
                action="/admin/announcements/{id}/edit"
                method="post"
            >
                <input
                    type="hidden"
                    name="expected_ver"
                    value="{ver}"
                >

                <input
                    type="hidden"
                    name="idempotency_key"
                    value="{edit_key}"
                >

                <input
                    type="hidden"
                    name="csrf_token"
                    value="{csrf_edit_key}"
                >

                <label>
                    Title:<br>
                    <input
                        type="text"
                        name="title"
                        value="{title_attribute}"
                    >
                </label>
                <br>

                <label>
                    Plain-text content:<br>
                    <textarea
                        name="text_content"
                        rows="20"
                        cols="80"
                    >{text_content}</textarea>
                </label>
                <br>

                <label>
                    HTML content:<br>
                    <textarea
                        name="html_content"
                        rows="20"
                        cols="80"
                    >{html_content}</textarea>
                </label>
                <br>

                <button type="submit">Save draft</button>
            </form>

            <h2>Publish</h2>

            <form
                action="/admin/announcements/{id}/publish"
                method="post"
            >
                <input
                    type="hidden"
                    name="expected_ver"
                    value="{ver}"
                >

                <input
                    type="hidden"
                    name="idempotency_key"
                    value="{publish_key}"
                >

                <input
                    type="hidden"
                    name="csrf_token"
                    value="{csrf_publish_key}"
                >

                <button type="submit">Publish</button>
            </form>

            <h2>Delete</h2>

            <form
                action="/admin/announcements/{id}/delete"
                method="post"
            >
                <input
                    type="hidden"
                    name="expected_ver"
                    value="{ver}"
                >

                <input
                    type="hidden"
                    name="idempotency_key"
                    value="{delete_key}"
                >

                <input
                    type="hidden"
                    name="csrf_token"
                    value="{csrf_delete_key}"
                >

                <button type="submit">Delete draft</button>
            </form>
            "#,
            id = announcement.id,
            ver = announcement.ver,
            edit_key = html_escape::encode_double_quoted_attribute(&idempotency_edit_key),
            publish_key = html_escape::encode_double_quoted_attribute(&idempotency_publish_key),
            delete_key = html_escape::encode_double_quoted_attribute(&idempotency_delete_key),
            csrf_edit_key = html_escape::encode_double_quoted_attribute(&csrf_edit_key),
            csrf_publish_key = html_escape::encode_double_quoted_attribute(&csrf_publish_key),
            csrf_delete_key = html_escape::encode_double_quoted_attribute(&csrf_delete_key),
        )
    } else {
        "<p>This announcement has been published.</p>".to_owned()
    };

    html(
        &title,
        flash_html,
        actions,
        announcement.ver,
        created_at,
        updated_at,
    )
}

fn html(
    title: &str,
    flash_html: &str,
    actions: String,
    ver: i16,
    created_at: String,
    updated_at: String,
) -> String {
    format!(
        r#"
        <!DOCTYPE html>
        <html lang="en">
            <head>
                <meta charset="utf-8">
                <title>{title}</title>
            </head>
            <body>
                <h1>{title}</h1>
                {flash_html}
                <p>
                    - Created: {created_at}
                    - Updated: {updated_at}
                    - Version: {ver}
                </p>

                {actions}

                <p>
                    <a href="/admin/announcements">&lt;- Back</a>
                </p>
            </body>
        </html>
        "#
    )
}
