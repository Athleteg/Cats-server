CREATE FUNCTION public.redact_confirmation_email_address()
RETURNS TRIGGER
LANGUAGE plpgsql
AS $$
BEGIN
    UPDATE public.user_confirmation_emails
    SET
        recipient_email = NULL,
        updated_at = clock_timestamp()
    WHERE user_id = OLD.id
        AND recipient_email IS NOT NULL;

    RETURN OLD;
END;
$$;

CREATE TRIGGER redact_confirmation_email_address_trg
BEFORE DELETE
ON public.users
FOR EACH ROW
EXECUTE FUNCTION public.redact_confirmation_email_address();
