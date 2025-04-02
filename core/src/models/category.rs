use sqlx::SqlitePool;

#[derive(sqlx::FromRow)]
pub struct Category {
    pub id: Option<i32>,
    pub parent: Option<i32>,
    pub name: String,
}

impl Category {
    pub fn new(name: &str) -> Self {
        Self {
            id: None,
            parent: None,
            name: name.to_string(),
        }
    }

    pub fn id(self, id: i32) -> Self {
        Self {
            id: Some(id),
            ..self
        }
    }

    pub fn parent(self, parent: i32) -> Self {
        Self {
            parent: Some(parent),
            ..self
        }
    }

    pub async fn save(&self, pool: &SqlitePool) {
        let mut conn = pool.acquire().await.unwrap();
        let query = if self.id.is_some() {
            if self.parent.is_some() {
                sqlx::query("UPDATE category SET name = $1, parent = $2 WHERE id = $3")
                    .bind(&self.name)
                    .bind(&self.parent)
                    .bind(&self.id)
            } else {
                sqlx::query("UPDATE category SET name = $1 WHERE id = $2")
                    .bind(&self.name)
                    .bind(&self.id)
            }
        } else {
            sqlx::query("INSERT INTO category (id, parent, name) VALUES ($1, $2, $3)")
                .bind(&self.id)
                .bind(&self.parent)
                .bind(&self.name)
        };
        query.execute(&mut *conn).await.unwrap();
    }

    pub async fn get(parent: Option<&Category>, name: &str, pool: &SqlitePool) -> Option<Category> {
        let query = if let Some(parent) = &parent {
            sqlx::query_as("SELECT id, name FROM category WHERE parent = $1 AND name = $2")
                .bind(&parent.id)
                .bind(name)
        } else {
            sqlx::query_as("SELECT id, name FROM category WHERE name = $1 AND parent IS NULL")
                .bind(name)
        };

        query.fetch_one(pool).await.ok()
    }

    pub async fn assert(path: &str, pool: &SqlitePool) -> Category {
        let mut category: Option<Category> = None;
        let mut walker = path.split('/');

        while let Some(frag) = walker.next() {
            let existing = Category::get(category.as_ref(), frag, pool).await;
            if existing.is_some() {
                category = existing;
            } else {
                let new = {
                    let tmp = Category::new(frag);
                    if let Some(parent) = &category {
                        tmp.parent(parent.id.unwrap())
                    } else {
                        tmp
                    }
                };
                new.save(pool).await;
                category = Some(new);
            }
        }
        category.unwrap()
    }

    pub async fn search(path: &str, pool: &SqlitePool) -> Option<Category> {
        let mut category: Option<Category> = None;
        let mut walker = path.split('/');
        while let Some(frag) = walker.next() {
            let existing = Category::get(category.as_ref(), frag, pool).await;
            if existing.is_some() {
                category = existing;
            } else {
                return None;
            }
        }
        category
    }

    pub async fn delete(&self, pool: &SqlitePool) {
        let mut conn = pool.acquire().await.unwrap();
        sqlx::query("DELETE FROM category WHERE id = $1")
            .bind(&self.id)
            .execute(&mut *conn)
            .await
            .unwrap();
    }
}
