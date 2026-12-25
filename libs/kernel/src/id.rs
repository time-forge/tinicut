use uuid::Uuid;

/// A new UUID v7: time-ordered, so new rows land at the end of the primary key index.
pub fn new_id() -> Uuid {
    Uuid::now_v7()
}
