//! Advanced query module for mstore.

use crate::error::{Error, Result};
use serde_json::Value;
use std::collections::HashMap;

/// Query builder for type-safe SQL construction.
pub struct QueryBuilder {
    table: String,
    select_columns: Vec<String>,
    where_clauses: Vec<WhereClause>,
    joins: Vec<JoinClause>,
    order_by: Vec<OrderByClause>,
    group_by: Vec<String>,
    having: Vec<WhereClause>,
    limit: Option<usize>,
    offset: Option<usize>,
    params: Vec<Value>,
}

/// WHERE clause.
#[derive(Debug, Clone)]
pub struct WhereClause {
    pub column: String,
    pub operator: SqlOperator,
    pub value: Option<Value>,
    pub logical_op: LogicalOperator,
}

/// SQL operators.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SqlOperator {
    Equals,
    NotEquals,
    GreaterThan,
    GreaterThanOrEqual,
    LessThan,
    LessThanOrEqual,
    Like,
    NotLike,
    In,
    NotIn,
    IsNull,
    IsNotNull,
    Between,
}

/// Logical operators.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogicalOperator {
    And,
    Or,
}

/// JOIN clause.
#[derive(Debug, Clone)]
pub struct JoinClause {
    pub join_type: JoinType,
    pub table: String,
    pub on_condition: String,
}

/// JOIN types.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JoinType {
    Inner,
    Left,
    Right,
    Full,
}

/// ORDER BY clause.
#[derive(Debug, Clone)]
pub struct OrderByClause {
    pub column: String,
    pub ascending: bool,
}

impl QueryBuilder {
    /// Create a new query builder.
    pub fn new(table: impl Into<String>) -> Self {
        Self {
            table: table.into(),
            select_columns: vec!["*".to_string()],
            where_clauses: Vec::new(),
            joins: Vec::new(),
            order_by: Vec::new(),
            group_by: Vec::new(),
            having: Vec::new(),
            limit: None,
            offset: None,
            params: Vec::new(),
        }
    }

    /// Select specific columns.
    pub fn select(mut self, columns: Vec<impl Into<String>>) -> Self {
        self.select_columns = columns.into_iter().map(|c| c.into()).collect();
        self
    }

    /// Add a WHERE condition.
    pub fn where_eq(mut self, column: impl Into<String>, value: impl Into<Value>) -> Self {
        self.where_clauses.push(WhereClause {
            column: column.into(),
            operator: SqlOperator::Equals,
            value: Some(value.into()),
            logical_op: LogicalOperator::And,
        });
        self
    }

    /// Add a WHERE condition with OR.
    pub fn or_where_eq(mut self, column: impl Into<String>, value: impl Into<Value>) -> Self {
        self.where_clauses.push(WhereClause {
            column: column.into(),
            operator: SqlOperator::Equals,
            value: Some(value.into()),
            logical_op: LogicalOperator::Or,
        });
        self
    }

    /// Add a LIKE condition.
    pub fn where_like(mut self, column: impl Into<String>, pattern: impl Into<String>) -> Self {
        self.where_clauses.push(WhereClause {
            column: column.into(),
            operator: SqlOperator::Like,
            value: Some(Value::String(pattern.into())),
            logical_op: LogicalOperator::And,
        });
        self
    }

    /// Add an IN condition.
    pub fn where_in(mut self, column: impl Into<String>, values: Vec<Value>) -> Self {
        self.where_clauses.push(WhereClause {
            column: column.into(),
            operator: SqlOperator::In,
            value: Some(Value::Array(values)),
            logical_op: LogicalOperator::And,
        });
        self
    }

    /// Add an IS NULL condition.
    pub fn where_null(mut self, column: impl Into<String>) -> Self {
        self.where_clauses.push(WhereClause {
            column: column.into(),
            operator: SqlOperator::IsNull,
            value: None,
            logical_op: LogicalOperator::And,
        });
        self
    }

    /// Add a BETWEEN condition.
    pub fn where_between(mut self, column: impl Into<String>, min: impl Into<Value>, max: impl Into<Value>) -> Self {
        self.where_clauses.push(WhereClause {
            column: column.into(),
            operator: SqlOperator::Between,
            value: Some(Value::Array(vec![min.into(), max.into()])),
            logical_op: LogicalOperator::And,
        });
        self
    }

    /// Add an INNER JOIN.
    pub fn inner_join(mut self, table: impl Into<String>, on: impl Into<String>) -> Self {
        self.joins.push(JoinClause {
            join_type: JoinType::Inner,
            table: table.into(),
            on_condition: on.into(),
        });
        self
    }

    /// Add a LEFT JOIN.
    pub fn left_join(mut self, table: impl Into<String>, on: impl Into<String>) -> Self {
        self.joins.push(JoinClause {
            join_type: JoinType::Left,
            table: table.into(),
            on_condition: on.into(),
        });
        self
    }

    /// Add ORDER BY.
    pub fn order_by(mut self, column: impl Into<String>, ascending: bool) -> Self {
        self.order_by.push(OrderByClause {
            column: column.into(),
            ascending,
        });
        self
    }

    /// Add GROUP BY.
    pub fn group_by(mut self, columns: Vec<impl Into<String>>) -> Self {
        self.group_by = columns.into_iter().map(|c| c.into()).collect();
        self
    }

    /// Add HAVING condition.
    pub fn having(mut self, column: impl Into<String>, operator: SqlOperator, value: impl Into<Value>) -> Self {
        self.having.push(WhereClause {
            column: column.into(),
            operator,
            value: Some(value.into()),
            logical_op: LogicalOperator::And,
        });
        self
    }

    /// Set LIMIT.
    pub fn limit(mut self, limit: usize) -> Self {
        self.limit = Some(limit);
        self
    }

    /// Set OFFSET.
    pub fn offset(mut self, offset: usize) -> Self {
        self.offset = Some(offset);
        self
    }

    /// Build the SQL query.
    pub fn build(self) -> (String, Vec<Value>) {
        let mut sql = String::new();
        let mut params = self.params;

        // SELECT
        sql.push_str("SELECT ");
        sql.push_str(&self.select_columns.join(", "));
        sql.push_str(" FROM ");
        sql.push_str(&self.table);

        // JOINs
        for join in &self.joins {
            let join_type = match join.join_type {
                JoinType::Inner => "INNER JOIN",
                JoinType::Left => "LEFT JOIN",
                JoinType::Right => "RIGHT JOIN",
                JoinType::Full => "FULL JOIN",
            };
            sql.push_str(&format!(" {} {} ON {}", join_type, join.table, join.on_condition));
        }

        // WHERE
        if !self.where_clauses.is_empty() {
            sql.push_str(" WHERE ");
            for (i, clause) in self.where_clauses.iter().enumerate() {
                if i > 0 {
                    sql.push_str(match clause.logical_op {
                        LogicalOperator::And => " AND ",
                        LogicalOperator::Or => " OR ",
                    });
                }
                sql.push_str(&clause.column);
                sql.push(' ');
                sql.push_str(match clause.operator {
                    SqlOperator::Equals => "=",
                    SqlOperator::NotEquals => "!=",
                    SqlOperator::GreaterThan => ">",
                    SqlOperator::GreaterThanOrEqual => ">=",
                    SqlOperator::LessThan => "<",
                    SqlOperator::LessThanOrEqual => "<=",
                    SqlOperator::Like => "LIKE",
                    SqlOperator::NotLike => "NOT LIKE",
                    SqlOperator::In => "IN",
                    SqlOperator::NotIn => "NOT IN",
                    SqlOperator::IsNull => "IS NULL",
                    SqlOperator::IsNotNull => "IS NOT NULL",
                    SqlOperator::Between => "BETWEEN",
                });

                if let Some(value) = &clause.value {
                    match clause.operator {
                        SqlOperator::In | SqlOperator::NotIn => {
                            if let Value::Array(arr) = value {
                                sql.push_str(" (");
                                for (j, v) in arr.iter().enumerate() {
                                    if j > 0 { sql.push_str(", "); }
                                    sql.push('?');
                                    params.push(v.clone());
                                }
                                sql.push(')');
                            }
                        }
                        SqlOperator::Between => {
                            if let Value::Array(arr) = value {
                                if arr.len() == 2 {
                                    sql.push_str(" ? AND ?");
                                    params.push(arr[0].clone());
                                    params.push(arr[1].clone());
                                }
                            }
                        }
                        SqlOperator::IsNull | SqlOperator::IsNotNull => {
                            // No parameter needed
                        }
                        _ => {
                            sql.push_str(" ?");
                            params.push(value.clone());
                        }
                    }
                }
            }
        }

        // GROUP BY
        if !self.group_by.is_empty() {
            sql.push_str(" GROUP BY ");
            sql.push_str(&self.group_by.join(", "));
        }

        // HAVING
        if !self.having.is_empty() {
            sql.push_str(" HAVING ");
            for (i, clause) in self.having.iter().enumerate() {
                if i > 0 { sql.push_str(" AND "); }
                sql.push_str(&clause.column);
                sql.push(' ');
                sql.push_str(match clause.operator {
                    SqlOperator::Equals => "=",
                    SqlOperator::NotEquals => "!=",
                    SqlOperator::GreaterThan => ">",
                    SqlOperator::GreaterThanOrEqual => ">=",
                    SqlOperator::LessThan => "<",
                    SqlOperator::LessThanOrEqual => "<=",
                    SqlOperator::Like => "LIKE",
                    SqlOperator::NotLike => "NOT LIKE",
                    _ => "=",
                });
                if let Some(value) = &clause.value {
                    sql.push_str(" ?");
                    params.push(value.clone());
                }
            }
        }

        // ORDER BY
        if !self.order_by.is_empty() {
            sql.push_str(" ORDER BY ");
            for (i, order) in self.order_by.iter().enumerate() {
                if i > 0 { sql.push_str(", "); }
                sql.push_str(&order.column);
                if order.ascending {
                    sql.push_str(" ASC");
                } else {
                    sql.push_str(" DESC");
                }
            }
        }

        // LIMIT
        if let Some(limit) = self.limit {
            sql.push_str(&format!(" LIMIT {}", limit));
        }

        // OFFSET
        if let Some(offset) = self.offset {
            sql.push_str(&format!(" OFFSET {}", offset));
        }

        (sql, params)
    }
}

/// Raw SQL query executor.
pub struct RawQuery<'a> {
    db: &'a crate::database::Database,
    sql: String,
    params: Vec<Value>,
}

impl<'a> RawQuery<'a> {
    /// Create a new raw query.
    pub fn new(db: &'a crate::database::Database, sql: impl Into<String>) -> Self {
        Self {
            db,
            sql: sql.into(),
            params: Vec::new(),
        }
    }

    /// Bind a parameter.
    pub fn bind(mut self, value: impl Into<Value>) -> Self {
        self.params.push(value.into());
        self
    }

    /// Bind multiple parameters.
    pub fn bind_all(mut self, values: Vec<Value>) -> Self {
        self.params.extend(values);
        self
    }

    /// Execute and return all rows as JSON.
    pub fn query_all(self) -> Result<Vec<HashMap<String, Value>>> {
        self.db.with_connection(|conn| {
            let mut stmt = conn.prepare(&self.sql)?;
            let param_refs: Vec<&dyn rusqlite::ToSql> = self.params.iter().map(|v| v as &dyn rusqlite::ToSql).collect();

            let column_names: Vec<String> = stmt.column_names().iter().map(|s| s.to_string()).collect();

            let rows = stmt.query_map(param_refs.as_slice(), |row| {
                let mut map = HashMap::new();
                for (i, name) in column_names.iter().enumerate() {
                    let val: Value = row.get(i)?;
                    map.insert(name.clone(), val);
                }
                Ok(map)
            })?;

            let mut results = Vec::new();
            for row in rows {
                results.push(row?);
            }
            Ok(results)
        })
    }

    /// Execute and return first row as JSON.
    pub fn query_one(self) -> Result<Option<HashMap<String, Value>>> {
        self.db.with_connection(|conn| {
            let mut stmt = conn.prepare(&self.sql)?;
            let param_refs: Vec<&dyn rusqlite::ToSql> = self.params.iter().map(|v| v as &dyn rusqlite::ToSql).collect();

            let column_names: Vec<String> = stmt.column_names().iter().map(|s| s.to_string()).collect();

            let result = stmt.query_row(param_refs.as_slice(), |row| {
                let mut map = HashMap::new();
                for (i, name) in column_names.iter().enumerate() {
                    let val: Value = row.get(i)?;
                    map.insert(name.clone(), val);
                }
                Ok(map)
            }).optional()?;

            Ok(result)
        })
    }

    /// Execute a statement (INSERT, UPDATE, DELETE).
    pub fn execute(self) -> Result<usize> {
        self.db.with_connection(|conn| {
            let mut stmt = conn.prepare(&self.sql)?;
            let param_refs: Vec<&dyn rusqlite::ToSql> = self.params.iter().map(|v| v as &dyn rusqlite::ToSql).collect();
            let rows = stmt.execute(param_refs.as_slice())?;
            Ok(rows)
        })
    }
}

/// Extension trait for database to create queries.
pub trait QueryExt {
    fn query(&self, table: impl Into<String>) -> QueryBuilder;
    fn raw_query(&self, sql: impl Into<String>) -> RawQuery;
}

impl QueryExt for crate::database::Database {
    fn query(&self, table: impl Into<String>) -> QueryBuilder {
        QueryBuilder::new(table)
    }

    fn raw_query(&self, sql: impl Into<String>) -> RawQuery {
        RawQuery::new(self, sql)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::StoreConfig;
    use crate::database::Database;
    use tempfile::TempDir;

    fn setup_db() -> Database {
        let temp_dir = TempDir::new().unwrap();
        let db_path = temp_dir.path().join("test.db");
        let evidence_path = temp_dir.path().join("evidence");

        let config = StoreConfig::new()
            .database_path(&db_path)
            .evidence_path(&evidence_path);

        Database::open(config).unwrap()
    }

    #[test]
    fn test_query_builder_select() {
        let query = QueryBuilder::new("entities")
            .select(vec!["id", "name", "entity_type"])
            .where_eq("entity_type", "domain")
            .order_by("created_at", false)
            .limit(10);

        let (sql, params) = query.build();
        assert!(sql.contains("SELECT id, name, entity_type"));
        assert!(sql.contains("FROM entities"));
        assert!(sql.contains("WHERE entity_type = ?"));
        assert!(sql.contains("ORDER BY created_at DESC"));
        assert!(sql.contains("LIMIT 10"));
        assert_eq!(params.len(), 1);
    }

    #[test]
    fn test_query_builder_joins() {
        let query = QueryBuilder::new("entities")
            .inner_join("investigations", "entities.investigation_id = investigations.id")
            .where_eq("investigations.status", "active")
            .select(vec!["entities.name", "investigations.name as inv_name"]);

        let (sql, params) = query.build();
        assert!(sql.contains("INNER JOIN investigations"));
        assert!(sql.contains("ON entities.investigation_id = investigations.id"));
        assert!(sql.contains("WHERE investigations.status = ?"));
        assert_eq!(params.len(), 1);
    }

    #[test]
    fn test_query_builder_in() {
        let query = QueryBuilder::new("entities")
            .where_in("entity_type", vec![
                serde_json::json!("domain"),
                serde_json::json!("ip_address"),
            ]);

        let (sql, params) = query.build();
        assert!(sql.contains("WHERE entity_type IN (?, ?)"));
        assert_eq!(params.len(), 2);
    }

    #[test]
    fn test_query_builder_between() {
        let query = QueryBuilder::new("observations")
            .where_between("collected_at", "2024-01-01", "2024-12-31");

        let (sql, params) = query.build();
        assert!(sql.contains("WHERE collected_at BETWEEN ? AND ?"));
        assert_eq!(params.len(), 2);
    }

    #[test]
    fn test_query_builder_is_null() {
        let query = QueryBuilder::new("entities")
            .where_null("description");

        let (sql, params) = query.build();
        assert!(sql.contains("WHERE description IS NULL"));
        assert_eq!(params.len(), 0);
    }

    #[test]
    fn test_query_builder_group_by_having() {
        let query = QueryBuilder::new("entities")
            .select(vec!["entity_type", "COUNT(*) as count"])
            .group_by(vec!["entity_type"])
            .having("count", SqlOperator::GreaterThan, serde_json::json!(5))
            .order_by("count", false);

        let (sql, params) = query.build();
        assert!(sql.contains("GROUP BY entity_type"));
        assert!(sql.contains("HAVING count > ?"));
        assert!(sql.contains("ORDER BY count DESC"));
        assert_eq!(params.len(), 1);
    }

    #[test]
    fn test_raw_query() {
        let db = setup_db();

        // Insert test data
        db.with_connection(|conn| {
            conn.execute(
                "INSERT INTO sources (id, source_type, name, reliability, created_at, updated_at, schema_version) VALUES (?, ?, ?, ?, ?, ?, ?)",
                rusqlite::params!["src_test1", "web", "Test Source", "high", "2024-01-01T00:00:00Z", "2024-01-01T00:00:00Z", "0.1.0"]
            ).unwrap();
        });

        let results = db.raw_query("SELECT * FROM sources WHERE source_type = ?")
            .bind("web")
            .query_all()
            .unwrap();

        assert_eq!(results.len(), 1);
        assert_eq!(results[0].get("name"), Some(&serde_json::json!("Test Source")));
    }

    #[test]
    fn test_raw_query_execute() {
        let db = setup_db();

        let rows = db.raw_query("INSERT INTO sources (id, source_type, name, reliability, created_at, updated_at, schema_version) VALUES (?, ?, ?, ?, ?, ?, ?)")
            .bind_all(vec![
                serde_json::json!("src_test2"),
                serde_json::json!("web"),
                serde_json::json!("Test Source 2"),
                serde_json::json!("medium"),
                serde_json::json!("2024-01-01T00:00:00Z"),
                serde_json::json!("2024-01-01T00:00:00Z"),
                serde_json::json!("0.1.0"),
            ])
            .execute()
            .unwrap();

        assert_eq!(rows, 1);
    }
}