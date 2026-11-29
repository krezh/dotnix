use super::{MIGRATIONS, read, write};
use crate::db;

#[test]
fn pins_keep_their_order_and_unpin_once() {
    let db = db::memory(MIGRATIONS);
    write(&db, "steam", true).unwrap();
    write(&db, "vesktop", true).unwrap();
    write(&db, "steam", true).unwrap();
    assert_eq!(read(&db).unwrap(), ["steam", "vesktop"]);
    write(&db, "steam", false).unwrap();
    assert_eq!(read(&db).unwrap(), ["vesktop"]);
}
