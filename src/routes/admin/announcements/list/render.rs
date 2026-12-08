use super::super::domain::{DraftSummary, PublishedSummary};

pub(super) fn list_page(
    drafts: &[DraftSummary],
    published_rows: &[PublishedSummary],
    flash_html: &str,
    idempotency_key: String,
    csrf_create_key: String,
) -> String {
    let draft_rows: String = drafts
        .iter()
        .map(|announcement| {
            let announcement_title = html_escape::encode_text(&announcement.title);

            format!(
                r#"
                <li>
                    <a href="/admin/announcements/{id}">
                        {announcement_title}
                    </a>
                    <p>
                        - Updated: {updated_at}
                        - Version: {ver}
                    </p>
                </li>
                "#,
                id = announcement.id,
                updated_at = announcement.updated_at.to_rfc3339(),
                ver = announcement.ver
            )
        })
        .collect();

    let published_rows: String = published_rows
        .iter()
        .map(|announcement| {
            let announcement_title = html_escape::encode_text(&announcement.title);

            format!(
                r#"
                <li>
                    <a href="/admin/announcements/{id}">
                        {announcement_title}
                    </a>
                    <p>
                        - Published: {published_at}
                    </p>
                </li>
                "#,
                id = announcement.id,
                published_at = announcement.published_at.to_rfc3339()
            )
        })
        .collect();

    let csrf_create_key = html_escape::encode_double_quoted_attribute(&csrf_create_key);
    let idempotency_key = html_escape::encode_double_quoted_attribute(&idempotency_key);

    html(
        draft_rows,
        published_rows,
        flash_html,
        &idempotency_key,
        &csrf_create_key,
    )
}

fn html(
    draft_rows: String,
    published_rows: String,
    flash_html: &str,
    idempotency_key: &str,
    csrf_create_key: &str,
) -> String {
    format!(
        r#"
        <!DOCTYPE html>
        <html lang="en">
            <head>
                <meta http-equiv="content-type" content="text/html; charset=utf-8">
                <title>Announcements</title>
            </head>
            <body>
                <h1>Announcements</h1>

                {flash_html}

                <h2>Create draft</h2>

                <form
                    action="/admin/announcements/drafts"
                    method="post"
                >
                    <label>
                        Title:<br>
                        <input type="text" name="title">
                    </label>
                    <br>

                    <label>
                        Plain-text content:<br>
                        <textarea
                            name="text_content"
                            rows="20"
                            cols="80"
                        ></textarea>
                    </label>
                    <br>

                    <label>
                        HTML content:<br>
                        <textarea
                            name="html_content"
                            rows="20"
                            cols="80"
                        ></textarea>
                    </label>
                    <br>

                    <input
                        type="hidden"
                        name="idempotency_key"
                        value="{idempotency_key}"
                    >

                    <input
                        type="hidden"
                        name="csrf_token"
                        value="{csrf_create_key}"
                    >

                    <button type="submit">Create draft</button>
                </form>

                <h2>Drafts</h2>
                <ul>{draft_rows}</ul>

                <h2>Published</h2>
                <ul>{published_rows}</ul>

                <p>
                    <a href="/admin/dashboard">&lt;- Back</a>
                </p>
            </body>
        </html>
        "#,
    )
}
