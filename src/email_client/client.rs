use super::{
    email_client_error::{EmailClientError, InvalidSenderEmailRepr},
    email_sender::EmailSender,
    email_sender_error::EmailSenderError,
};
use crate::{config, domain};
use secrecy::ExposeSecret;

const POSTMARK_API_ERROR_CODE_HEADER: &str = "X-PM-ApiErrorCode";
const POSTMARK_AUTH_TOKEN_NAME: &str = "X-Postmark-Server-Token";

/// Email client used by the application.
pub enum EmailClient {
    /// Dev client that does not send emails over the network.
    Dev(NoOpEmailClient),

    /// HTTP client backed by Postmark.
    Http(PostmarkEmailClient),
}

impl EmailClient {
    /// Creates an email client for the selected environment.
    ///
    /// # Errors
    ///
    /// Returns [`EmailClientError`] if the HTTP client cannot be constructed,
    /// the sender email is invalid, or the Postmark URL is invalid.
    pub fn create(
        email_env: config::EmailClientEnv,
        base_url: &str,
        sender_email: &str,
        auth_token: secrecy::SecretString,
        email_client_response_timeout_milis: std::time::Duration,
    ) -> Result<Self, EmailClientError> {
        match email_env {
            config::EmailClientEnv::Dev => Ok(Self::Dev(NoOpEmailClient)),
            config::EmailClientEnv::Http => Ok(Self::Http(PostmarkEmailClient::new(
                base_url,
                sender_email,
                auth_token,
                email_client_response_timeout_milis,
            )?)),
        }
    }
}

impl TryFrom<config::EmailClientSettings> for EmailClient {
    type Error = EmailClientError;

    fn try_from(value: config::EmailClientSettings) -> Result<Self, Self::Error> {
        let (email_env, base_url, sender_email, auth_token, email_client_response_timeout_milis) =
            value.into_parts();
        Self::create(
            email_env,
            &base_url,
            &sender_email,
            auth_token,
            email_client_response_timeout_milis,
        )
    }
}

impl EmailSender for EmailClient {
    async fn send_email(
        &self,
        recipient: &domain::UserEmail,
        subject: &str,
        html_content: &str,
        plain_content: &str,
    ) -> Result<(), EmailSenderError> {
        match self {
            EmailClient::Dev(client) => {
                client
                    .send_email(recipient, subject, html_content, plain_content)
                    .await
            }
            EmailClient::Http(client) => {
                client
                    .send_email(recipient, subject, html_content, plain_content)
                    .await
            }
        }
    }
}

#[derive(serde::Serialize)]
#[serde(rename_all(serialize = "PascalCase"))]
struct SendEmailRequest<'a> {
    from: &'a str,
    to: &'a str,
    subject: &'a str,
    html_body: &'a str,
    text_body: &'a str,
}

/// Postmark HTTP email client.
///
/// More info: https://postmarkapp.com/developer/user-guide/send-email-with-api#send-a-single-email
pub struct PostmarkEmailClient {
    http_client: reqwest::Client,
    email_endpoint: reqwest::Url,
    sender: domain::UserEmail,
    auth_token: secrecy::SecretString,
}

impl PostmarkEmailClient {
    fn new(
        base_url: &str,
        sender_email: &str,
        auth_token: secrecy::SecretString,
        email_client_response_timeout_milis: std::time::Duration,
    ) -> Result<Self, EmailClientError> {
        let base_url = reqwest::Url::parse(base_url).map_err(EmailClientError::InvalidBaseUrl)?;
        let email_endpoint = base_url
            .join("email")
            .map_err(EmailClientError::InvalidEmailEndpoint)?;
        let parsed_email = domain::UserEmail::parse(sender_email)
            .map_err(InvalidSenderEmailRepr::invalid_email)?;
        let http_client = reqwest::Client::builder()
            .timeout(email_client_response_timeout_milis)
            .build()
            .map_err(EmailClientError::HttpClientCreation)?;
        Ok(Self {
            http_client,
            email_endpoint,
            sender: parsed_email,
            auth_token,
        })
    }
}

impl EmailSender for PostmarkEmailClient {
    async fn send_email(
        &self,
        recipient: &domain::UserEmail,
        subject: &str,
        html_content: &str,
        text_content: &str,
    ) -> Result<(), EmailSenderError> {
        let json_body = SendEmailRequest {
            from: self.sender.expose_to_str(),
            to: recipient.expose_to_str(),
            subject,
            html_body: html_content,
            text_body: text_content,
        };

        // https://postmarkapp.com/developer/api/overview#error-codes
        let response = self
            .http_client
            .post(self.email_endpoint.clone())
            .header(POSTMARK_AUTH_TOKEN_NAME, self.auth_token.expose_secret())
            .json(&json_body)
            .send()
            .await?;

        let status = response.status();

        if status.is_success() {
            return Ok(());
        }

        let api_code = response
            .headers()
            .get(POSTMARK_API_ERROR_CODE_HEADER)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.trim().parse::<u32>().ok());

        Err(EmailSenderError::Rejected { status, api_code })
    }
}

/// Development email client that suppresses delivery.
///
/// **This client must not be used in production.**
pub struct NoOpEmailClient;

impl EmailSender for NoOpEmailClient {
    async fn send_email(
        &self,
        recipient: &domain::UserEmail,
        subject: &str,
        _html_content: &str,
        plain_content: &str,
    ) -> Result<(), EmailSenderError> {
        tracing::debug!(
            recipient = %recipient.expose_to_str(),
            subject = %subject,
            email_body = %plain_content,
            "DEV email client - email has not been sent!"
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::EmailFailureKind;
    use super::*;
    use fake::{Fake, faker};
    use secrecy::SecretString;
    use wiremock::{Mock, MockServer, ResponseTemplate, matchers};

    const EMAIL_CLIENT_RESPONSE_TIMEOUT: std::time::Duration =
        std::time::Duration::from_millis(200);

    struct MockEmailData {
        email_server: MockServer,
        email_client_auth_token: SecretString,
        sender_email: String,
        email_client: PostmarkEmailClient,
        recipient_email: domain::UserEmail,
        subject: String,
        content: String,
    }

    impl MockEmailData {
        async fn new() -> Self {
            let email_server = MockServer::start().await;
            let sender_email: String = faker::internet::en::SafeEmail().fake();
            let email_client_auth_token = SecretString::from(fake::Faker.fake::<String>());
            let email_client = {
                PostmarkEmailClient::new(
                    &email_server.uri(),
                    &sender_email,
                    email_client_auth_token.clone(),
                    EMAIL_CLIENT_RESPONSE_TIMEOUT,
                )
                .expect("Should be provided with valid sender email.")
            };
            let recipient_email: String = faker::internet::en::SafeEmail().fake();
            let recipient_email =
                domain::UserEmail::parse(&recipient_email).expect("Email should be valid one.");
            let subject: String = faker::lorem::en::Sentence(1..2).fake();
            let content: String = faker::lorem::en::Paragraph(1..10).fake();
            Self {
                email_server,
                email_client_auth_token,
                sender_email,
                email_client,
                recipient_email,
                subject,
                content,
            }
        }
    }

    #[tokio::test]
    async fn send_email_sends_the_expected_request() {
        // Arrange
        let mock_email_data = MockEmailData::new().await;

        Mock::given(matchers::method("POST"))
            .and(matchers::path("/email"))
            .and(matchers::header(
                POSTMARK_AUTH_TOKEN_NAME,
                mock_email_data.email_client_auth_token.expose_secret(),
            ))
            .and(matchers::header("Content-Type", "application/json"))
            .and(matchers::body_json(serde_json::json!({
                "From": &mock_email_data.sender_email,
                "To": mock_email_data.recipient_email.expose_to_str(),
                "Subject": &mock_email_data.subject,
                "HtmlBody": &mock_email_data.content,
                "TextBody": &mock_email_data.content
            })))
            .respond_with(ResponseTemplate::new(200))
            .expect(1)
            .mount(&mock_email_data.email_server)
            .await;

        // Act
        mock_email_data
            .email_client
            .send_email(
                &mock_email_data.recipient_email,
                &mock_email_data.subject,
                &mock_email_data.content,
                &mock_email_data.content,
            )
            .await
            .expect("Should be success flow.");

        // Assert
    }

    #[tokio::test]
    async fn send_email_succeeds_if_the_server_returns_200() {
        // Arrange
        let mock_email_data = MockEmailData::new().await;

        Mock::given(matchers::any())
            .respond_with(ResponseTemplate::new(200))
            .expect(1)
            .mount(&mock_email_data.email_server)
            .await;

        // Act
        let res = mock_email_data
            .email_client
            .send_email(
                &mock_email_data.recipient_email,
                &mock_email_data.subject,
                &mock_email_data.content,
                &mock_email_data.content,
            )
            .await;

        // Assert
        assert!(res.is_ok(), "Expected OK, got err: {res:?}")
    }

    #[tokio::test]
    async fn send_email_fails_if_the_server_returns_500() {
        // Arrange
        let mock_email_data = MockEmailData::new().await;

        Mock::given(matchers::any())
            .respond_with(ResponseTemplate::new(500))
            .expect(1)
            .mount(&mock_email_data.email_server)
            .await;

        // Act
        let res = mock_email_data
            .email_client
            .send_email(
                &mock_email_data.recipient_email,
                &mock_email_data.subject,
                &mock_email_data.content,
                &mock_email_data.content,
            )
            .await;

        // Assert
        assert!(res.is_err(), "Expected ERR, got OK: {res:?}")
    }

    #[tokio::test]
    async fn send_email_times_out_if_the_server_takes_too_long() {
        // Arrange
        let mock_email_data = MockEmailData::new().await;
        let response = ResponseTemplate::new(200).set_delay(std::time::Duration::from_secs(180)); // 3 min delay.

        Mock::given(matchers::any())
            .respond_with(response)
            .expect(1)
            .mount(&mock_email_data.email_server)
            .await;

        // Act
        let res = mock_email_data
            .email_client
            .send_email(
                &mock_email_data.recipient_email,
                &mock_email_data.subject,
                &mock_email_data.content,
                &mock_email_data.content,
            )
            .await;

        // Assert
        assert!(res.is_err(), "Expected ERR, got OK: {res:?}")
    }

    #[tokio::test]
    async fn inactive_recipient_is_permanent_but_sender_config_error_is_transient() {
        let data = MockEmailData::new().await;
        Mock::given(matchers::any())
            .respond_with(ResponseTemplate::new(422).insert_header("X-PM-ApiErrorCode", "406"))
            .up_to_n_times(1)
            .mount(&data.email_server)
            .await;
        Mock::given(matchers::any())
            .respond_with(ResponseTemplate::new(422).insert_header("X-PM-ApiErrorCode", "300"))
            .mount(&data.email_server)
            .await;

        let send = || {
            data.email_client.send_email(
                &data.recipient_email,
                &data.subject,
                &data.content,
                &data.content,
            )
        };
        assert!(matches!(
            send().await.unwrap_err().kind(),
            EmailFailureKind::Permanent
        ));
        assert!(matches!(
            send().await.unwrap_err().kind(),
            EmailFailureKind::Transient
        ));
    }
}
