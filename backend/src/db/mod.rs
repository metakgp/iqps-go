//! Database stuff. See submodules also.

use color_eyre::eyre::eyre;
use sqlx::{PgPool, Postgres, Row, Transaction, postgres::PgPoolOptions, prelude::FromRow};
use std::time::Duration;

use crate::{
    env::EnvVars,
    pathutils::{PaperCategory, Paths},
    qp::{self, AdminDashboardQP, Exam, LibraryQP, Semester},
    routing::{EditReq, FileDetails},
};

mod models;
mod queries;

/// The database
pub struct Database {
    connection: PgPool,
}

#[derive(FromRow)]
/// Needed this to use the `query_as()` function of sqlx. There is probably a better way to do this but this is my first time, sorry.
struct Breh {
    id: i32,
}

impl Database {
    /// Creates a new database connection given the environment variables.
    pub async fn new(env_vars: &EnvVars) -> Result<Self, sqlx::Error> {
        let database_url = format!(
            "postgres://{}:{}@{}:{}/{}",
            env_vars.db_user,
            env_vars.db_password,
            env_vars.db_host,
            env_vars.db_port,
            env_vars.db_name
        );

        let conn_pool = PgPoolOptions::new()
            .max_connections(5)
            .acquire_timeout(Duration::from_secs(3))
            .connect(&database_url)
            .await?;

        Ok(Self {
            connection: conn_pool,
        })
    }

    /// Fetches the list of all unapproved papers
    pub async fn get_unapproved_papers(&self) -> Result<Vec<qp::AdminDashboardQP>, sqlx::Error> {
        let query_sql = queries::get_all_unapproved_query();
        let papers: Vec<qp::AdminDashboardQP> = sqlx::query_as(&query_sql)
            .fetch_all(&self.connection)
            .await?;

        Ok(papers)
    }

    /// Returns the number of unapproved papers
    pub async fn get_unapproved_papers_count(&self) -> Result<i64, sqlx::Error> {
        let count: (i64,) = sqlx::query_as(queries::GET_UNAPPROVED_COUNT)
            .fetch_one(&self.connection)
            .await?;

        Ok(count.0)
    }

    /// Searches for papers from a given query. Uses some voodoo black magic by @rajivharlalka
    pub async fn search_papers(
        &self,
        query: &str,
        exam_filter: Vec<Exam>,
    ) -> Result<Vec<qp::BaseQP>, sqlx::Error> {
        let query_sql = queries::get_qp_search_query(exam_filter);
        let query = sqlx::query_as(&query_sql).bind(query);

        let papers: Vec<qp::BaseQP> = query.fetch_all(&self.connection).await?;

        Ok(papers)
    }

    pub async fn get_paper_by_id(&self, id: i32) -> Result<qp::AdminDashboardQP, sqlx::Error> {
        let query_sql = queries::get_get_paper_by_id_query();
        let query = sqlx::query_as(&query_sql).bind(id);

        let paper: qp::AdminDashboardQP = query.fetch_one(&self.connection).await?;

        Ok(paper)
    }

    /// Edit's a paper's details.
    ///
    /// - Sets the `approved_by` field to the username if approved.
    /// - Sets the `filelink` to:
    ///     - For library papers, remains unchanged
    ///     - For uploaded papers, approved papers are moved to the approved directory and renamed `id_coursecode_coursename_year_semester_exam.pdf` and unapproved papers are moved to the unapproved directory and named `id.pdf`
    /// - Deletes `replace` papers from the database.
    ///
    /// Returns the database transaction, the old filelink and the new paper details ([`crate::qp::AdminDashboardQP`])
    pub async fn edit_paper(
        &self,
        edit_req: EditReq,
        username: &str,
        env_vars: &EnvVars,
    ) -> Result<(Transaction<'_, Postgres>, String, AdminDashboardQP), color_eyre::eyre::Error>
    {
        let EditReq {
            id,
            course_code,
            course_name,
            year,
            semester,
            exam,
            approve_status,
            note,
            replace,
        } = edit_req;

        let current_details = self.get_paper_by_id(id).await?;

        // Construct the final values to be inserted into the db
        let course_code = course_code.unwrap_or(current_details.qp.course_code);
        let course_name = course_name.unwrap_or(current_details.qp.course_name);
        let year = year.unwrap_or(current_details.qp.year);
        let semester: String = String::from(
            &semester
                .map(|sem| Semester::try_from(sem.as_str()))
                .transpose()?
                .unwrap_or(current_details.qp.semester),
        );
        let exam: String = String::from(
            &exam
                .map(|exam| Exam::try_from(exam.as_str()))
                .transpose()?
                .unwrap_or(current_details.qp.exam),
        );
        let approve_status = approve_status.unwrap_or(current_details.approve_status);

        // Set the new filelink
        let old_filelink = current_details.qp.filelink;

        let new_filelink = if current_details.qp.from_library {
            old_filelink.clone()
        } else if approve_status {
            env_vars.paths.get_slug(
                &format!(
                    "{}.pdf",
                    Paths::sanitize_path(&format!(
                        "{}_{}_{}_{}_{}_{}",
                        id, course_code, course_name, year, semester, exam
                    ))
                ),
                PaperCategory::Approved,
            )
        } else {
            env_vars
                .paths
                .get_slug(&format!("{}.pdf", id), PaperCategory::Unapproved)
        };

        let mut tx = self.connection.begin().await?;

        let query_sql = queries::get_edit_paper_query(approve_status);
        let query = sqlx::query_as(&query_sql)
            .bind(id)
            .bind(&course_code)
            .bind(&course_name)
            .bind(year)
            .bind(&semester)
            .bind(&exam)
            .bind(&note)
            .bind(approve_status)
            .bind(&new_filelink);

        let query = if approve_status {
            query.bind(username)
        } else {
            query
        };

        let new_qp: AdminDashboardQP = query.fetch_one(&mut *tx).await?;

        // Delete the replaced papers
        for replace_id in replace {
            let rows_affected = sqlx::query(queries::SOFT_DELETE_ANY_BY_ID)
                .bind(replace_id)
                .execute(&mut *tx)
                .await?
                .rows_affected();

            if rows_affected > 1 {
                tx.rollback().await?;
                return Err(eyre!(
                    "Error: {} (> 1) papers were deleted. Rolling back.",
                    rows_affected
                ));
            }
        }

        Ok((tx, old_filelink, new_qp))
    }

    /// Sets the `is_deleted` field to true and `approve_status` to false. Only deletes uploaded papers.
    ///
    /// Returns a boolean that represents whether a db entry was affected or not. If more than one entry was affected, an error will be thrown and the transaction will be rolled back.
    pub async fn soft_delete(&self, id: i32) -> Result<bool, color_eyre::eyre::Error> {
        let mut tx = self.connection.begin().await?;

        let rows_affected = sqlx::query(queries::SOFT_DELETE_ANY_BY_ID)
            .bind(id)
            .execute(&mut *tx)
            .await?
            .rows_affected();

        if rows_affected > 1 {
            tx.rollback().await?;
            Err(eyre!(
                "Error: {} (> 1) papers were deleted. Rolling back.",
                rows_affected
            ))
        } else {
            tx.commit().await?;
            Ok(rows_affected == 1)
        }
    }

    /// Gets all soft-deleted papers from the database
    pub async fn get_soft_deleted_papers(&self) -> Result<Vec<AdminDashboardQP>, sqlx::Error> {
        let query_sql = queries::get_get_soft_deleted_papers_query();
        let papers: Vec<AdminDashboardQP> = sqlx::query_as(&query_sql)
            .fetch_all(&self.connection)
            .await?;

        Ok(papers)
    }

    /// Returns the IDs of the trashed papers restored to the approval queue.
    pub async fn restore_trashed_papers(&self, ids: &[i32]) -> Result<Vec<i32>, sqlx::Error> {
        sqlx::query_scalar(queries::RESTORE_TRASHED_PAPERS)
            .bind(ids)
            .fetch_all(&self.connection)
            .await
    }

    /// Returns the transaction and file link after deleting a paper still in the trash.
    pub async fn hard_delete(
        &self,
        id: i32,
    ) -> Result<Option<(Transaction<'_, Postgres>, String)>, sqlx::Error> {
        let mut tx = self.connection.begin().await?;
        let filelink = sqlx::query_scalar(queries::HARD_DELETE_BY_ID)
            .bind(id)
            .fetch_optional(&mut *tx)
            .await?;
        Ok(filelink.map(|filelink| (tx, filelink)))
    }

    /// Returns all papers that match one or more of the specified properties exactly. `course_name` is required, other properties are optional.
    pub async fn get_similar_papers(
        &self,
        course_code: &str,
        year: Option<i32>,
        semester: Option<&String>,
        exam: Option<&String>,
    ) -> Result<Vec<AdminDashboardQP>, sqlx::Error> {
        let query_sql = queries::get_similar_papers_query(
            queries::ADMIN_DASHBOARD_QP_FIELDS,
            false,
            year.is_some(),
            semester.is_some(),
            exam.is_some(),
        );
        let query = sqlx::query_as(&query_sql).bind(course_code);

        let query = query.bind(year);
        let query = query.bind(semester);
        let query = query.bind(exam);

        let papers: Vec<qp::AdminDashboardQP> = query.fetch_all(&self.connection).await?;

        Ok(papers)
    }

    /// Returns all **approved** papers that match one or more of the specified properties exactly, with only the public (search) fields. `course_code` is required, other properties are optional.
    ///
    /// Used by the public upload page to warn about possible duplicates.
    pub async fn get_similar_approved_papers(
        &self,
        course_code: &str,
        year: Option<i32>,
        semester: Option<&String>,
        exam: Option<&String>,
    ) -> Result<Vec<qp::BaseQP>, sqlx::Error> {
        let query_sql = queries::get_similar_papers_query(
            queries::SEARCH_QP_FIELDS,
            true,
            year.is_some(),
            semester.is_some(),
            exam.is_some(),
        );
        let query = sqlx::query_as(&query_sql).bind(course_code);

        let query = query.bind(year);
        let query = query.bind(semester);
        let query = query.bind(exam);

        let papers: Vec<qp::BaseQP> = query.fetch_all(&self.connection).await?;

        Ok(papers)
    }

    /// Inserts a new uploaded question paper into the database. Uses a placeholder for the filelink which should be replaced once the id is known using the [crate::db::Database::update_filelink] function.
    ///
    /// Returns a tuple with the transaction and the id of the inserted paper.
    pub async fn insert_new_uploaded_qp<'c>(
        &self,
        file_details: FileDetails,
    ) -> Result<(Transaction<'c, Postgres>, i32), color_eyre::eyre::Error> {
        // The upload handler validates each file before calling this function so it can
        // report a useful per-file error. Keep the check here as well so no other caller
        // can insert metadata that the read path is unable to decode.
        file_details
            .validate()
            .map_err(|message| eyre!("Invalid question paper details: {}.", message))?;

        let mut tx = self.connection.begin().await?;

        let FileDetails {
            course_code,
            course_name,
            year,
            exam,
            semester,
            note,
            ..
        } = file_details;

        let query = sqlx::query_as(queries::INSERT_NEW_QP)
            .bind(course_code)
            .bind(course_name)
            .bind(year)
            .bind(exam)
            .bind(semester)
            .bind(note)
            .bind("placeholder_filelink")
            .bind(false);

        let Breh { id } = query.fetch_one(&mut *tx).await?;

        Ok((tx, id))
    }

    /// Inserts a new library question paper into the database. Uses a placeholder for the filelink which should be replaced once the id is known using the [crate::db::Database::update_filelink] function.
    ///
    /// Returns a tuple with the transaction and the id of the inserted paper.
    pub async fn insert_new_library_qp<'c>(
        &self,
        paper: &LibraryQP,
    ) -> Result<(Transaction<'c, Postgres>, i32), color_eyre::eyre::Error> {
        let mut tx = self.connection.begin().await?;

        let LibraryQP {
            course_code,
            course_name,
            year,
            exam,
            semester,
            approve_status,
            ..
        } = paper;

        let query = sqlx::query_as(queries::INSERT_NEW_LIBRARY_QP)
            .bind(course_code)
            .bind(course_name)
            .bind(year)
            .bind(exam)
            .bind(semester)
            .bind("")
            .bind("placeholder_filelink")
            .bind(approve_status);

        let Breh { id } = query.fetch_one(&mut *tx).await?;

        Ok((tx, id))
    }

    /// Updates filelink for an uploaded question paper uploaded using the [crate::db::Database::insert_new_uploaded_qp] or [crate::db::Database::insert_new_library_qp] function. Takes the same transaction that the previous function used.
    pub async fn update_filelink(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        id: i32,
        file_link: &str,
    ) -> Result<(), color_eyre::eyre::Error> {
        let query = sqlx::query(queries::UPDATE_FILELINK)
            .bind(id)
            .bind(file_link);

        query.execute(&mut **tx).await?;

        Ok(())
    }
    
    /// Get total number of approved papers
    pub async fn get_approved_count(&self) -> Result<i64, color_eyre::eyre::Error> {
        let query = sqlx::query(queries::GET_APPROVED_COUNT);
        let count = query.fetch_one(&self.connection).await?;
        Ok(count.get(0))
    }

    /// Get total number of courses
    pub async fn get_total_courses_count(&self) -> Result<i64, color_eyre::eyre::Error> {
        let query = sqlx::query(queries::GET_TOTAL_COURSES_COUNT);
        let count = query.fetch_one(&self.connection).await?;
        Ok(count.get(0))
    }
}
