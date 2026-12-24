//! Identifiers.
//!
//! Rows are identified by UUIDv7: unique across devices without coordination,
//! and sortable by creation time.

/// The Home space. Fixed, so every device has the same Home row and they
/// merge into one under sync. Must match the id seeded by the first migration.
pub const HOME_SPACE_ID: &str = "00000000-0000-7000-8000-000000000001";

pub fn new_id() -> String {
    uuid::Uuid::now_v7().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_version_7_and_unique() {
        let a = new_id();
        let b = new_id();
        assert_ne!(a, b);
        let parsed = uuid::Uuid::parse_str(&a).expect("a uuid");
        assert_eq!(parsed.get_version_num(), 7);
    }

    #[test]
    fn the_home_id_is_a_well_formed_uuid() {
        let parsed = uuid::Uuid::parse_str(HOME_SPACE_ID).expect("a uuid");
        assert_eq!(parsed.get_version_num(), 7);
        assert_eq!(parsed.to_string(), HOME_SPACE_ID);
    }
}
