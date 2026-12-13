//! Typed bindings for the small PostgreSQL-dialect surface used in HawDB.
//! No client text is interpolated into SQL or Cypher statements.
use super::{Error, Result};
use clumsies_memory::Id;
use hawdb::{DatabaseTransaction, Row, Value};

pub(in crate::personal) type Connection<'a> = DatabaseTransaction<'a>;
pub(in crate::personal) fn key(id: Id) -> Value {
    Value::String(id.to_string())
}
pub(in crate::personal) fn optional(id: Option<Id>) -> Value {
    id.map(key).unwrap_or(Value::Null)
}
pub(in crate::personal) fn string(s: &str) -> Value {
    Value::String(s.into())
}

pub(in crate::personal) trait Statements {
    fn rows(&mut self, sql: &str, params: &[Value]) -> Result<Vec<Row>>;
    fn one(&mut self, sql: &str, params: &[Value]) -> Result<Option<Row>>;
    fn exec(&mut self, sql: &str, params: &[Value]) -> Result<()>;
    fn count(&mut self, sql: &str, params: &[Value]) -> Result<i64>;
}
impl Statements for Connection<'_> {
    fn rows(&mut self, sql: &str, params: &[Value]) -> Result<Vec<Row>> {
        Ok(self.query_sql_with_params(sql, params)?.rows.into_rows())
    }
    fn one(&mut self, sql: &str, params: &[Value]) -> Result<Option<Row>> {
        let mut rows = self.rows(sql, params)?;
        if rows.len() > 1 {
            return Err(Error::Integrity);
        }
        Ok(rows.pop())
    }
    fn exec(&mut self, sql: &str, params: &[Value]) -> Result<()> {
        self.query_sql_with_params(sql, params)?;
        Ok(())
    }
    fn count(&mut self, sql: &str, params: &[Value]) -> Result<i64> {
        self.one(sql, params)?.ok_or(Error::Integrity)?.int("n")
    }
}

pub(in crate::personal) trait Fields {
    fn text(&self, name: &str) -> Result<&str>;
    fn bytes(&self, name: &str) -> Result<&[u8]>;
    fn flag(&self, name: &str) -> Result<bool>;
    fn int(&self, name: &str) -> Result<i64>;
    fn id(&self, name: &str) -> Result<Id>;
    fn optional_id(&self, name: &str) -> Result<Option<Id>>;
    fn optional_int(&self, name: &str) -> Result<Option<i64>>;
    fn optional_text(&self, name: &str) -> Result<Option<&str>>;
}
impl Fields for Row {
    fn text(&self, name: &str) -> Result<&str> {
        self.optional_text(name)?.ok_or(Error::Integrity)
    }
    fn optional_text(&self, name: &str) -> Result<Option<&str>> {
        match self.get(name) {
            Some(Value::String(s)) => Ok(Some(s)),
            Some(Value::Null) => Ok(None),
            _ => Err(Error::Integrity),
        }
    }
    fn bytes(&self, name: &str) -> Result<&[u8]> {
        match self.get(name) {
            Some(Value::Binary(b)) => Ok(b),
            _ => Err(Error::Integrity),
        }
    }
    fn flag(&self, name: &str) -> Result<bool> {
        match self.get(name) {
            Some(Value::Bool(v)) => Ok(*v),
            _ => Err(Error::Integrity),
        }
    }
    fn int(&self, name: &str) -> Result<i64> {
        self.optional_int(name)?.ok_or(Error::Integrity)
    }
    fn optional_int(&self, name: &str) -> Result<Option<i64>> {
        match self.get(name) {
            Some(Value::Int(i)) => Ok(Some(*i)),
            Some(Value::Null) => Ok(None),
            _ => Err(Error::Integrity),
        }
    }
    fn id(&self, name: &str) -> Result<Id> {
        self.optional_id(name)?.ok_or(Error::Integrity)
    }
    fn optional_id(&self, name: &str) -> Result<Option<Id>> {
        self.optional_text(name)?
            .map(|v| Id::parse_str(v).map_err(|_| Error::Integrity))
            .transpose()
    }
}
