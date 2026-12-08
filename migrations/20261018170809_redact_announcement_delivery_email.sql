-- Redact Announcement Delivery Email in Admin Announcement Deliveries table

-- BEFORE DELETE is intentional. It redacts while recipient_user_id
-- still contains the user UUID.
-- Afterwards, the foreign-key action sets recipient_user_id to NULL.

CREATE FUNCTION public.redact_announcement_delivery_email()
RETURNS trigger
LANGUAGE plpgsql
AS $$
BEGIN
    UPDATE public.admin_announcement_deliveries
    SET
        recipient_email = NULL,
        updated_at = clock_timestamp()
    WHERE recipient_user_id = OLD.id
        AND recipient_email IS NOT NULL;

    RETURN OLD;
END;
$$;

CREATE TRIGGER redact_announcement_delivery_email_trg
BEFORE DELETE
ON public.users
FOR EACH ROW
EXECUTE FUNCTION public.redact_announcement_delivery_email();
