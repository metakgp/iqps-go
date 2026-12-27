//! All endpoint handlers and their response types.
//!
//! All endpoints accept JSON or URL query parameters as the request. The response of each handler is a [`BackendResponse`] serialized as JSON and the return type of the handler function determines the schema of the data sent in the response (if successful)
//!
//! The request format is described

use axum::{
    body::Bytes,
    extract::{Json, Multipart},
    http::StatusCode,
    Extension,
};
use chrono::Datelike;
use color_eyre::eyre::{eyre, ContextCompat, Result};
use http::HeaderMap;
use serde::Serialize;
use tokio::fs;

use std::collections::HashMap;

use axum::extract::{Query, State};
use serde::Deserialize;

use crate::{
    auth::{self, Auth},
    pathutils::PaperCategory,
    qp::{self, AdminDashboardQP, Exam, Semester, WithUrl},
    slack::send_slack_message,
};

use super::{AppError, BackendResponse, HandlerState};

/// The return type of a handler function. T is the data type returned if the operation was a success
type HandlerReturn<T> = Result<(StatusCode, BackendResponse<T>), AppError>;

/// Healthcheck route. Returns a `Hello World.` message if healthy.
pub async fn healthcheck() -> HandlerReturn<()> {
    Ok(BackendResponse::ok("Hello, World.".into(), ()))
}

/// Fetches all the unapproved papers.
pub async fn get_unapproved(State(state): HandlerState) -> HandlerReturn<Vec<AdminDashboardQP>> {
    let papers = state.db.get_unapproved_papers().await?;

    let papers = papers
        .into_iter()
        .map(|paper| paper.with_url(&state.env_vars))
        .collect::<Result<Vec<qp::AdminDashboardQP>, color_eyre::eyre::Error>>()?;

    Ok(BackendResponse::ok(
        format!("Successfully fetched {} papers.", papers.len()),
        papers,
    ))
}

/// Gets all papers which have been soft-deleted.
pub async fn get_trash(State(state): HandlerState) -> HandlerReturn<Vec<AdminDashboardQP>> {
    let papers = state.db.get_soft_deleted_papers().await?;

    let papers = papers
        .into_iter()
        .map(|paper| paper.with_url(&state.env_vars))
        .collect::<Result<Vec<qp::AdminDashboardQP>, color_eyre::eyre::Error>>()?;

    Ok(BackendResponse::ok(
        format!("Successfully fetched {} papers.", papers.len()),
        papers,
    ))
}

/// Fetches a paper by id.
pub async fn get_paper_details(
    State(state): HandlerState,
    Query(params): Query<HashMap<String, String>>,
) -> HandlerReturn<AdminDashboardQP> {
    if let Some(id) = params.get("id") {
        if let Ok(id) = id.parse::<i32>() {
            let paper = state.db.get_paper_by_id(id).await?;
            let paper_with_url = paper.with_url(&state.env_vars)?;
            Ok(BackendResponse::ok(
                "Successfully fetched the paper.".into(),
                paper_with_url,
            ))
        } else {
            Ok(BackendResponse::error(
                "Invalid `id` URL parameter.".into(),
                StatusCode::BAD_REQUEST,
            ))
        }
    } else {
        Ok(BackendResponse::error(
            "`id` URL parameter is required.".into(),
            StatusCode::BAD_REQUEST,
        ))
    }
}

/// Searches for question papers given a query and an optional `exam` parameter.
///
/// # Request Query Parameters
/// * `query`: The query string to search in the question papers (searches course name or code)
/// * `exam` (optional): A comma-separated string of exam types to filter. Leave empty to match any exam.
pub async fn search(
    State(state): HandlerState,
    Query(params): Query<HashMap<String, String>>,
) -> HandlerReturn<Vec<qp::BaseQP>> {
    let response = if let Some(query) = params.get("query") {
        let exam_query_str = params
            .get("exam")
            .map(|value| value.to_owned())
            .unwrap_or("".into());

        if let Ok(exam_filter) = exam_query_str
            .split(',')
            .filter(|val| !val.trim().is_empty())
            .map(Exam::try_from)
            .collect::<Result<Vec<Exam>, _>>()
        {
            let papers = state
                .db
                .search_papers(query, exam_filter)
                .await?
                .into_iter()
                .map(|paper| paper.with_url(&state.env_vars))
                .collect::<Result<Vec<qp::BaseQP>, color_eyre::eyre::Error>>()?;

            Ok(BackendResponse::ok(
                format!("Successfully fetched {} papers.", papers.len()),
                papers,
            ))
        } else {
            Ok(BackendResponse::error(
                "Invalid `exam` URL parameter.".into(),
                StatusCode::BAD_REQUEST,
            ))
        }
    } else {
        Ok(BackendResponse::error(
            "`query` URL parameter is required.".into(),
            StatusCode::BAD_REQUEST,
        ))
    };

    response
}

#[derive(Deserialize)]
/// The request format for the OAuth endpoint
pub struct OAuthReq {
    code: String,
}

#[derive(Serialize)]
/// The response format for the OAuth endpoint
pub struct OAuthRes {
    token: String,
}

/// Takes a Github OAuth code and returns a JWT auth token to log in a user if authorized
///
/// Request format - [`OAuthReq`]
pub async fn oauth(
    State(state): HandlerState,
    Json(body): Json<OAuthReq>,
) -> HandlerReturn<OAuthRes> {
    if let Some(token) = auth::authenticate_user(&body.code, &state.env_vars).await? {
        Ok(BackendResponse::ok(
            "Successfully authorized the user.".into(),
            OAuthRes { token },
        ))
    } else {
        Ok(BackendResponse::error(
            "Error: User unauthorized.".into(),
            StatusCode::UNAUTHORIZED,
        ))
    }
}

#[derive(Serialize)]
/// The response format for the user profile endpoint
pub struct ProfileRes {
    token: String,
    username: String,
}

/// Returns a user's profile (the JWT and username) if authorized and the token is valid. Can be used to check if the user is logged in.
pub async fn profile(Extension(auth): Extension<Auth>) -> HandlerReturn<ProfileRes> {
    Ok(BackendResponse::ok(
        "Successfully authorized the user.".into(),
        ProfileRes {
            token: auth.jwt,
            username: auth.username,
        },
    ))
}

#[derive(Deserialize)]
/// The request format for the paper edit endpoint
pub struct EditReq {
    pub id: i32,
    pub course_code: Option<String>,
    pub course_name: Option<String>,
    pub year: Option<i32>,
    pub semester: Option<String>,
    pub exam: Option<String>,
    pub note: Option<String>,
    pub approve_status: Option<bool>,
    pub replace: Vec<i32>,
}

/// Paper edit endpoint (for admin dashboard)
/// Takes a JSON request body. The `id` field is required.
/// Other optional fields can be set to change that particular value in the paper.
///
/// Request format - [`EditReq`]
pub async fn edit(
    Extension(auth): Extension<Auth>,
    State(state): HandlerState,
    Json(body): Json<EditReq>,
) -> HandlerReturn<AdminDashboardQP> {
    // Edit the database entry
    let (tx, old_filelink, new_qp) = state
        .db
        .edit_paper(body, &auth.username, &state.env_vars)
        .await?;

    // Copy the actual file
    let old_filepath = state.env_vars.paths.get_path_from_slug(&old_filelink);
    let new_filepath = state.env_vars.paths.get_path_from_slug(&new_qp.qp.filelink);

    if old_filepath != new_filepath {
        if let Err(e) = fs::copy(old_filepath, new_filepath).await {
            tracing::error!("Error copying file: {}", e);

            tx.rollback().await?;
            Ok(BackendResponse::error(
                "Error copying question paper file.".into(),
                StatusCode::INTERNAL_SERVER_ERROR,
            ))
        } else {
            // Commit the transaction
            tx.commit().await?;

            Ok(BackendResponse::ok(
                "Successfully updated paper details.".into(),
                new_qp.with_url(&state.env_vars)?,
            ))
        }
    } else {
        // Commit the transaction
        tx.commit().await?;
        Ok(BackendResponse::ok(
            "Successfully updated paper details.".into(),
            new_qp.with_url(&state.env_vars)?,
        ))
    }
}

#[derive(Deserialize)]
/// The details for an uploaded question paper file
pub struct FileDetails {
    pub course_code: String,
    pub course_name: String,
    pub year: i32,
    pub exam: String,
    pub semester: String,
    pub filename: String,
    pub note: String,
}

impl FileDetails {
    /// Checks the fields that are persisted as text but decoded into stricter types
    /// when a paper is read back from the database.
    ///
    /// The upload endpoint is public, so this cannot rely on the frontend validation.
    /// If an invalid `exam` or `semester` reaches the database, every query that
    /// decodes the affected row fails, taking the admin dashboard down with it.
    pub(crate) fn validate(&self) -> Result<(), String> {
        if !is_valid_course_code(&self.course_code) {
            return Err(
                "Invalid course code. Expected two letters followed by five digits.".into(),
            );
        }

        let course_name = self.course_name.trim();
        if course_name.is_empty() || course_name.eq_ignore_ascii_case("unknown course") {
            return Err("Invalid course name.".into());
        }

        let current_year = chrono::Utc::now().year();
        if self.year < 1900 || self.year > current_year {
            return Err(format!(
                "Invalid year. Expected a year between 1900 and {}.",
                current_year
            ));
        }

        if self.exam.is_empty() {
            return Err(
                "Invalid exam type. Expected midsem, endsem, or ct followed by an optional number."
                    .into(),
            );
        }
        Exam::try_from(self.exam.as_str()).map_err(|_| {
            format!(
                "Invalid exam type '{}'. Expected midsem, endsem, or ct followed by an optional number.",
                self.exam
            )
        })?;

        if self.semester.is_empty() {
            return Err("Invalid semester. Expected autumn or spring.".into());
        }
        Semester::try_from(self.semester.as_str()).map_err(|_| {
            format!(
                "Invalid semester '{}'. Expected autumn or spring.",
                self.semester
            )
        })?;

        Ok(())
    }
}

/// Returns true when the course code has the `XX12345` format used by IIT Kharagpur.
fn is_valid_course_code(course_code: &str) -> bool {
    let bytes = course_code.as_bytes();

    bytes.len() == 7
        && bytes[..2].iter().all(|byte| byte.is_ascii_alphabetic())
        && bytes[2..].iter().all(|byte| byte.is_ascii_digit())
}

/// 10 MiB file size limit
const FILE_SIZE_LIMIT: usize = 10 << 20;
#[derive(Serialize)]
/// The status of an uploaded question paper file
pub struct UploadStatus {
    /// The filename
    filename: String,
    /// Whether the file was successfully uploaded
    status: &'static str,
    /// A message describing the status
    message: String,
}

impl UploadStatus {
    fn ok(filename: String) -> Self {
        Self {
            filename,
            status: "success",
            message: "Successfully uploaded paper.".into(),
        }
    }

    fn error(filename: String, message: String) -> Self {
        Self {
            filename,
            status: "error",
            message,
        }
    }
}

/// Uploads question papers to the server
///
/// Request format - Multipart form with a `file_details` field of the format [`FileDetails`]
pub async fn upload(
    State(state): HandlerState,
    mut multipart: Multipart,
) -> HandlerReturn<Vec<UploadStatus>> {
    let mut files = Vec::<(HeaderMap, Bytes)>::new();
    let mut file_details: String = "".into();

    while let Some(field) = multipart.next_field().await? {
        let name = field
            .name()
            .ok_or(eyre!("Error parsing file upload multipart field."))?
            .to_string();

        if name == "files" {
            files.push((field.headers().clone(), field.bytes().await?));
        } else if name == "file_details" {
            if file_details.is_empty() {
                file_details = field.text().await?;
            } else {
                return Ok(BackendResponse::error(
                    "Error: Multiple `file_details` fields found.".into(),
                    StatusCode::BAD_REQUEST,
                ));
            }
        }
    }

    let files = files;
    let file_details: Vec<FileDetails> = match serde_json::from_str(&file_details) {
        Ok(details) => details,
        Err(e) => {
            return Ok(BackendResponse::error(
                format!("Invalid `file_details` field: {}", e),
                StatusCode::BAD_REQUEST,
            ));
        }
    };

    if files.len() > state.env_vars.max_upload_limit {
        return Ok(BackendResponse::error(
            format!(
                "Only upto {} files can be uploaded. Found {}.",
                state.env_vars.max_upload_limit,
                files.len()
            ),
            StatusCode::BAD_REQUEST,
        ));
    }

    if files.len() != file_details.len() {
        return Ok(BackendResponse::error(
            "Error: Number of files and file details array length do not match.".into(),
            StatusCode::BAD_REQUEST,
        ));
    }

    let files_iter = files.into_iter().zip(file_details.into_iter());
    let mut upload_statuses = Vec::<UploadStatus>::new();

    for ((file_headers, file_data), details) in files_iter {
        let filename = details.filename.clone();

        if let Err(message) = details.validate() {
            upload_statuses.push(UploadStatus::error(filename, message));
            continue;
        }

        if file_data.len() > FILE_SIZE_LIMIT {
            upload_statuses.push(UploadStatus::error(
                filename,
                format!(
                    "File size too big. Only files upto {} MiB are allowed.",
                    FILE_SIZE_LIMIT >> 20
                ),
            ));
            continue;
        }

        if let Some(content_type) = file_headers.get("content-type") {
            if content_type != "application/pdf" {
                upload_statuses.push(UploadStatus::error(
                    filename,
                    "Only PDFs are supported.".into(),
                ));
                continue;
            }
        } else {
            upload_statuses.push(UploadStatus::error(
                filename,
                "`content-type` header not found. File type could not be determined.".into(),
            ));
            continue;
        }

        // Insert the db entry
        let (mut tx, id) = state.db.insert_new_uploaded_qp(details).await?;

        // Create the new filelink (slug)
        let filelink_slug = state
            .env_vars
            .paths
            .get_slug(&format!("{}.pdf", id), PaperCategory::Unapproved);

        // Update the filelink in the db
        if state
            .db
            .update_filelink(&mut tx, id, &filelink_slug)
            .await
            .is_ok()
        {
            let filepath = state.env_vars.paths.get_path_from_slug(&filelink_slug);

            // Write the file data
            if fs::write(&filepath, file_data).await.is_ok() {
                if tx.commit().await.is_ok() {
                    upload_statuses.push(UploadStatus::ok(filename));
                    continue;
                } else {
                    // Transaction commit failed, delete the file
                    fs::remove_file(filepath).await?;
                    upload_statuses.push(UploadStatus::error(
                        filename,
                        "Error: Database transaction failed.".into(),
                    ));
                    continue;
                }
            } else {
                tx.rollback().await?;
            }

            // If the write fails, rollback the transaction, else commit it.
        } else {
            tx.rollback().await?;

            upload_statuses.push(UploadStatus::error(
                filename,
                "Error updating the filelink".into(),
            ));
            continue;
        }

        upload_statuses.push(UploadStatus::error(filename,
            "THIS SHOULD NEVER HAPPEN. REPORT IMMEDIATELY. ~~ALSO THIS WOULDN'T HAPPEN IF RUST HAD STABLE ASYNC CLOSURES.~~ CORRECTION: ASYNC CLOSURES ARE STABLE. THE ALTERNATIVE IS INSANE. THIS IS BETTER.".into()));
    }

    let uploaded_count = upload_statuses
        .iter()
        .filter(|status| status.status == "success")
        .count();

    if uploaded_count > 0 {
        let total_count = state.db.get_unapproved_papers_count().await?;
        let message = format!(
            "🔔 {} uploaded to IQPS!\n\n<https://qp.metakgp.org/admin|Review> | Total Unapproved papers: *{}*",
            if uploaded_count == 1 {
                "A new paper was".into()
            } else {
                format!("{} new papers were", uploaded_count)
            },
            total_count
        );

        let _ = send_slack_message(&state.env_vars.slack_webhook_url, &message).await;
    }

    Ok(BackendResponse::ok(
        format!("Successfully processed {} files", upload_statuses.len()),
        upload_statuses,
    ))
}

#[derive(Deserialize)]
/// The request format for the delete endpoint
pub struct DeleteReq {
    id: i32,
}

/// (Soft) Deletes a given paper.
///
/// Request format - [`DeleteReq`]
pub async fn delete(State(state): HandlerState, Json(body): Json<DeleteReq>) -> HandlerReturn<()> {
    let paper_deleted = state.db.soft_delete(body.id).await?;

    if paper_deleted {
        Ok(BackendResponse::ok(
            "Succesfully deleted the paper.".into(),
            (),
        ))
    } else {
        Ok(BackendResponse::error(
            "No paper was changed. Either the paper does not exist, or is already deleted.".into(),
            StatusCode::BAD_REQUEST,
        ))
    }
}

#[derive(Deserialize)]
/// The request format for bulk trash actions.
pub struct PaperIds {
    ids: Vec<i32>,
}

/// Restores papers from the trash and returns the IDs moved to the approval queue.
pub async fn restore(
    State(state): HandlerState,
    Json(body): Json<PaperIds>,
) -> HandlerReturn<Vec<i32>> {
    if body.ids.is_empty() {
        return Ok(BackendResponse::error(
            "Select at least one paper to restore.".into(),
            StatusCode::BAD_REQUEST,
        ));
    }

    let restored_ids = state.db.restore_trashed_papers(&body.ids).await?;
    let message = match restored_ids.len() {
        0 => "The selected papers are no longer in the trash.".into(),
        1 => "Restored 1 paper to the approval queue.".into(),
        count => format!("Restored {} papers to the approval queue.", count),
    };

    Ok(BackendResponse::ok(message, restored_ids))
}

#[derive(Serialize)]
/// The status of a paper to be deleted
pub struct DeleteStatus {
    id: i32,
    status: &'static str,
    message: &'static str,
}

impl DeleteStatus {
    fn ok(id: i32) -> Self {
        Self {
            id,
            status: "success",
            message: "Successfully hard deleted the paper.",
        }
    }

    fn error(id: i32, message: &'static str) -> Self {
        Self {
            id,
            status: "error",
            message,
        }
    }
}

/// Hard deletes papers from a list of ids.
///
/// Request format - [`PaperIds`]
pub async fn hard_delete(
    State(state): HandlerState,
    Json(body): Json<PaperIds>,
) -> HandlerReturn<Vec<DeleteStatus>> {
    let mut delete_statuses = Vec::<DeleteStatus>::new();
    let mut deleted_count = 0;
    for id in body.ids {
        let Some((tx, filelink)) = state.db.hard_delete(id).await? else {
            delete_statuses.push(DeleteStatus::error(id, "Paper is no longer in the trash."));
            continue;
        };
        let filepath = state.env_vars.paths.get_path_from_slug(&filelink);
        if fs::remove_file(&filepath).await.is_ok() {
            if tx.commit().await.is_ok() {
                delete_statuses.push(DeleteStatus::ok(id));
                deleted_count += 1;
            } else {
                delete_statuses.push(DeleteStatus::error(id, "Error committing the transaction."));
            }
        } else {
            tx.rollback().await?;
            delete_statuses.push(DeleteStatus::error(id, "Failed to delete file."));
        }
    }

    let message = if deleted_count > 0 {
        format!("Successfully hard deleted {} papers.", deleted_count)
    } else {
        "No papers were deleted.".into()
    };

    Ok(BackendResponse::ok(message, delete_statuses))
}

/// Fetches all question papers that match one or more properties specified. `course_name` is compulsory.
///
/// # Request Query Parameters
/// * `course_code`: The course code of the question paper. (required)
/// * `year` (optional): The year of the question paper.
/// * `course_name` (optional): The course name (exact).
/// * `semester` (optional): The semester (autumn/spring)
/// * `exam` (optional): The exam field (midsem/endsem/ct)
pub async fn similar(
    State(state): HandlerState,
    Query(body): Query<HashMap<String, String>>,
) -> HandlerReturn<Vec<AdminDashboardQP>> {
    if !body.contains_key("course_code") {
        return Ok(BackendResponse::error(
            "Error: `course_code` is required.".into(),
            StatusCode::BAD_REQUEST,
        ));
    }

    let papers = state
        .db
        .get_similar_papers(
            body.get("course_code")
                .context("Expected course code to be here.")?,
            body.get("year")
                .map(|year| year.parse::<i32>())
                .transpose()?,
            body.get("semester"),
            body.get("exam"),
        )
        .await?
        .into_iter()
        .map(|paper| paper.with_url(&state.env_vars))
        .collect::<Result<Vec<AdminDashboardQP>>>()?;

    Ok(BackendResponse::ok(
        format!("Found {} similar papers.", papers.len()),
        papers,
    ))
}

/// Fetches all **approved** question papers that match the given details, for the public upload page to warn about possible duplicates. Unlike [`similar`], this needs no authentication, never returns unapproved papers and only returns the public (search) fields.
///
/// # Request Query Parameters
/// * `course_code`: The course code of the question paper. (required)
/// * `year` (optional): The year of the question paper.
/// * `semester` (optional): The semester (autumn/spring)
/// * `exam` (optional): The exam field (midsem/endsem/ct)
pub async fn similar_public(
    State(state): HandlerState,
    Query(body): Query<HashMap<String, String>>,
) -> HandlerReturn<Vec<qp::BaseQP>> {
    let Some(course_code) = body.get("course_code") else {
        return Ok(BackendResponse::error(
            "Error: `course_code` is required.".into(),
            StatusCode::BAD_REQUEST,
        ));
    };

    let Ok(year) = body.get("year").map(|year| year.parse::<i32>()).transpose() else {
        return Ok(BackendResponse::error(
            "Error: `year` must be a number.".into(),
            StatusCode::BAD_REQUEST,
        ));
    };

    let papers = state
        .db
        .get_similar_approved_papers(course_code, year, body.get("semester"), body.get("exam"))
        .await?
        .into_iter()
        .map(|paper| paper.with_url(&state.env_vars))
        .collect::<Result<Vec<qp::BaseQP>>>()?;

    Ok(BackendResponse::ok(
        format!("Found {} similar papers.", papers.len()),
        papers,
    ))
}

#[derive(Serialize)]
pub struct Stats {
    total_papers: i64,
    total_courses: i64,
}

/// Get statistics about the database
pub async fn get_stats(State(state): HandlerState) -> HandlerReturn<Stats> {
    let total_papers = state.db.get_approved_count().await?;
    let total_courses = state.db.get_total_courses_count().await?;
    Ok(BackendResponse::ok(format!("Found {} papers.", total_papers), Stats { total_papers, total_courses }))
}

#[cfg(test)]
mod tests {
    use chrono::Datelike;

    use super::FileDetails;

    fn valid_details() -> FileDetails {
        FileDetails {
            course_code: "CS10003".into(),
            course_name: "Programming and Data Structures".into(),
            year: 2024,
            exam: "midsem".into(),
            semester: "autumn".into(),
            filename: "CS10003_2024.pdf".into(),
            note: String::new(),
        }
    }

    #[test]
    fn accepts_every_supported_exam_and_semester() {
        for exam in ["midsem", "endsem", "ct", "ct1", "ct12"] {
            let mut details = valid_details();
            details.exam = exam.into();
            assert!(details.validate().is_ok(), "rejected exam {}", exam);
        }

        for semester in ["autumn", "spring"] {
            let mut details = valid_details();
            details.semester = semester.into();
            assert!(
                details.validate().is_ok(),
                "rejected semester {}",
                semester
            );
        }
    }

    #[test]
    fn rejects_unknown_exam_and_semester() {
        let mut details = valid_details();
        details.exam = "winter".into();
        assert!(details.validate().is_err());

        let mut details = valid_details();
        details.semester = "monsoon".into();
        assert!(details.validate().is_err());
    }

    #[test]
    fn rejects_empty_exam_and_semester() {
        let mut details = valid_details();
        details.exam.clear();
        assert!(details.validate().is_err());

        let mut details = valid_details();
        details.semester.clear();
        assert!(details.validate().is_err());
    }

    #[test]
    fn rejects_malformed_course_codes() {
        for course_code in ["", "CS1000", "CS100033", "C110003", "CS1000A", "C S10003"] {
            let mut details = valid_details();
            details.course_code = course_code.into();
            assert!(
                details.validate().is_err(),
                "accepted course code {:?}",
                course_code
            );
        }

        let mut details = valid_details();
        details.course_code = "cs10003".into();
        assert!(details.validate().is_ok());
    }

    #[test]
    fn rejects_missing_course_names() {
        for course_name in ["", "   ", "Unknown Course"] {
            let mut details = valid_details();
            details.course_name = course_name.into();
            assert!(
                details.validate().is_err(),
                "accepted course name {:?}",
                course_name
            );
        }
    }

    #[test]
    fn rejects_out_of_range_years() {
        for year in [0, 1899, chrono::Utc::now().year() + 1] {
            let mut details = valid_details();
            details.year = year;
            assert!(details.validate().is_err(), "accepted year {}", year);
        }
    }
}
