use super::{idempotency_key::IdempotencyKey, operation::OperationKey, store::IdempotencyStore};
use sha2::Digest;

pub(super) fn advisory_lock_id<S>(
    store: &S,
    operation_key: &OperationKey,
    idempotency_key: &IdempotencyKey,
) -> i64
where
    S: IdempotencyStore,
{
    let mut hasher = sha2::Sha256::new();

    // 1. principal name
    hash_part(&mut hasher, S::LOCK_NAMESPACE.as_bytes());

    // 2. + owner id
    hash_part(&mut hasher, store.owner_id().as_bytes());

    // 3. + operation key
    hash_part(&mut hasher, operation_key.as_ref().as_bytes());

    // 4. + idempotency key
    hash_part(&mut hasher, idempotency_key.as_ref().as_bytes());

    let digest = hasher.finalize();

    // PostgreSQL pg_advisory_xact_lock uses 64bit key for its lock, so we take first 8 bytes.
    let mut lock_id_bytes = [0_u8; 8];
    lock_id_bytes.copy_from_slice(&digest[..8]);

    i64::from_be_bytes(lock_id_bytes)
}

fn hash_part(hasher: &mut sha2::Sha256, part: &[u8]) {
    // ["ab", "c"] → [length 2]["ab"][length 1]["c"]
    // ["a", "bc"] → [length 1]["a"][length 2]["bc"]
    let len = u64::try_from(part.len())
        .expect("validated advisory-lock component length must fit into u64");
    hasher.update(len.to_be_bytes());
    hasher.update(part);
}
