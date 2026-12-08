-- Protect published Admin Announcements table

CREATE FUNCTION enforce_admin_announcement_immutability()
RETURNS trigger
LANGUAGE plpgsql
AS $$
DECLARE
    changed_at timestamptz;
BEGIN
    changed_at := clock_timestamp();

    -- Announcement must always begin as draft.
    -- create draft → optionally edit → publish
    IF TG_OP = 'INSERT' THEN
        IF NEW.published_at IS NOT NULL THEN
            RAISE EXCEPTION
                'the new announcement must be created as draft';
        END IF;

        IF NEW.ver <> 1 THEN
            RAISE EXCEPTION
                'the new announcement must start at version 1';
        END IF;

        NEW.created_at := changed_at;
        NEW.updated_at := changed_at;

        RETURN NEW;
    END IF;


    -- Draft might be deleted; Publish announcement might not.
    IF TG_OP = 'DELETE' THEN
        IF OLD.published_at IS NOT NULL THEN
            RAISE EXCEPTION
                'published announcement % can not be deleted',
                OLD.id;
        END IF;

        RETURN OLD;
    END IF;


    -- The primary identity, owner and creation time never change.
    IF NEW.id IS DISTINCT FROM OLD.id
        OR NEW.created_by_admin_id IS DISTINCT FROM OLD.created_by_admin_id
        OR NEW.created_at IS DISTINCT FROM OLD.created_at
    THEN
        RAISE EXCEPTION
            'announcement identity, creator or creation time cannot change';
    END IF;


    -- Once published, every column is immutable.
    IF OLD.published_at IS NOT NULL THEN
        RAISE EXCEPTION
            'published announcement % cannot be modified',
            OLD.id;
    END IF;


    -- Publishing and content editing must be separate operations.
    IF NEW.published_at IS NOT NULL THEN
        -- Publishing must not simultaneously change content or version.
        IF NEW.title IS DISTINCT FROM OLD.title
            OR NEW.text_content IS DISTINCT FROM OLD.text_content
            OR NEW.html_content IS DISTINCT FROM OLD.html_content
            OR NEW.ver IS DISTINCT FROM OLD.ver
        THEN
            RAISE EXCEPTION
                'announcement content cannot be changed while publishing';
        END IF;

        NEW.updated_at := changed_at;
        NEW.published_at := changed_at;
    ELSE
        IF OLD.ver >= 255 THEN
            RAISE EXCEPTION
                'announcement % reached the maximum draft version',
                OLD.id;
        END IF;

        -- Every draft update advances the optimistic-locking version once.
        IF NEW.ver <> OLD.ver + 1 THEN
            RAISE EXCEPTION
                'the draft update must increment the version exactly once';
        END IF;

        NEW.updated_at := changed_at;
    END IF;

    RETURN NEW;
END;
$$;

CREATE TRIGGER admin_announcements_immutability_trg
BEFORE INSERT OR UPDATE OR DELETE
ON admin_announcements
FOR EACH ROW
EXECUTE FUNCTION enforce_admin_announcement_immutability();
