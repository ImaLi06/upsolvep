//! `Id<T>` <-> SQLite INTEGER. Implemented here, not in model/, so the model
//! does not depend on rusqlite.

use rusqlite::types::{FromSql, FromSqlResult, ToSql, ToSqlOutput, ValueRef};

use crate::model::Id;

impl<T> ToSql for Id<T> {
    fn to_sql(&self) -> rusqlite::Result<ToSqlOutput<'_>> {
        Ok(self.get().into())
    }
}

impl<T> FromSql for Id<T> {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        i64::column_result(value).map(Id::new)
    }
}

#[cfg(test)]
mod tests {
    use rusqlite::Connection;

    use super::*;

    struct Thing;

    #[test]
    fn round_trips_through_sql() {
        let conn = Connection::open_in_memory().unwrap();
        let id: Id<Thing> = Id::new(42);
        let back: Id<Thing> = conn.query_row("SELECT ?1", [id], |r| r.get(0)).unwrap();
        assert_eq!(back, id);

        let none: Option<Id<Thing>> = conn.query_row("SELECT NULL", [], |r| r.get(0)).unwrap();
        assert_eq!(none, None);
        let text = conn.query_row("SELECT 'x'", [], |r| r.get::<_, Id<Thing>>(0));
        assert!(text.is_err());
    }
}
