//! ### Environment Variables
//!
//!  Each field in the struct `EnvVars` corresponds to an environment variable. The environment variable name will be in all capitals. The default values are set using the `arg()` macro of the `clap` crate. Check the source code for the defaults.

use std::path::PathBuf;

use hmac::{digest::InvalidLength, Hmac, Mac};
use sha2::Sha256;

use crate::pathutils::Paths;

pub struct EnvVars {
    // Database
    /// Database name
    pub db_name: String,
    /// Database hostname
    pub db_host: String,
    /// Database port
    pub db_port: String,
    /// Database username
    pub db_user: String,
    /// Database password
    pub db_password: String,

    // Auth
    /// GitHub app client id (public token)
    pub gh_client_id: String,
    /// GitHub app client secret
    pub gh_client_secret: String,
    /// JWT encryption secret (make it a long, randomized string)
    jwt_secret: String,
    /// Github organization name
    pub gh_org_name: String,
    /// Github organization team slug (this team has access to admin dashboard)
    pub gh_org_team_slug: String,
    /// The usernames of the admins (additional to org team members, comma separated)
    pub gh_admin_usernames: String,
    /// URL of Slack webhook for sending notifications
    pub slack_webhook_url: String,

    // Other configs
    /// Maximum number of papers that can be uploaded at a time
    pub max_upload_limit: usize,
    /// Location where logs are stored
    pub log_location: PathBuf,

    // Paths
    /// The URL of the static files server (odin's vault)
    static_files_url: String,
    /// The path where static files are served from
    static_file_storage_location: PathBuf,
    /// The path where uploaded papers are stored temporarily, relative to the `static_file_storage_location`
    uploaded_qps_path: PathBuf,
    /// The path where library papers (scrapped) are stored, relative to the `static_file_storage_location`
    library_qps_path: PathBuf,

    // Server
    /// The port the server listens on
    pub server_port: i32,

    // CORS
    /// List of origins allowed (as a list of values separated by commas `origin1, origin2`)
    pub cors_allowed_origins: String,

    /// All paths must be handled using this
    pub paths: Paths,
}

impl EnvVars {
    /// Parses the environment variables into the struct
    pub fn parse() -> Result<Self, Box<dyn std::error::Error>> {
        Self::parse_with(|key| std::env::var(key))
    }

    fn parse_with(
        read_var: impl Fn(&str) -> Result<String, std::env::VarError>,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let db_name = read_var("DB_NAME")?;
        let db_host = read_var("DB_HOST")?;
        let db_port = read_var("DB_PORT")?;
        let db_user = read_var("DB_USER")?;
        let db_password = read_var("DB_PASSWORD")?;
        let gh_client_id = read_var("GH_CLIENT_ID")?;
        let jwt_secret = read_var("JWT_SECRET")?;
        let gh_client_secret = read_var("GH_CLIENT_SECRET")?;
        let gh_org_name = read_var("GH_ORG_NAME").unwrap_or_default();
        let gh_org_team_slug = read_var("GH_ORG_TEAM_SLUG").unwrap_or_default();
        let gh_admin_usernames = read_var("GH_ADMIN_USERNAMES").unwrap_or_default();
        let slack_webhook_url = read_var("SLACK_WEBHOOK_URL").unwrap_or_default();
        let max_upload_limit: usize = read_var("MAX_UPLOAD_LIMIT")
            .map(|s| s.parse())
            .unwrap_or(Ok(10))?;
        let log_location = read_var("LOG_LOCATION")
            .unwrap_or("./log/application.log".to_string())
            .into();
        let static_files_url =
            read_var("STATIC_FILES_URL").unwrap_or("https://static.metakgp.org".to_string());
        let static_file_storage_location = read_var("STATIC_FILE_STORAGE_LOCATION")
            .unwrap_or("/srv/static".to_string())
            .into();
        let uploaded_qps_path = read_var("UPLOADED_QPS_PATH")
            .unwrap_or("/iqps/uploaded".to_string())
            .into();
        let library_qps_path = read_var("LIBRARY_QPS_PATH")
            .unwrap_or("/peqp/qp".to_string())
            .into();
        let server_port: i32 = read_var("SERVER_PORT")
            .map(|s| s.parse())
            .unwrap_or(Ok(8080))?;
        let cors_allowed_origins = read_var("CORS_ALLOWED_ORIGINS")
            .unwrap_or("https://qp.metakgp.org,http://localhost:5173".to_string());

        Ok(Self {
            db_name,
            db_host,
            db_port,
            db_user,
            db_password,
            gh_client_id,
            jwt_secret,
            gh_client_secret,
            gh_org_name,
            gh_org_team_slug,
            gh_admin_usernames,
            slack_webhook_url,
            max_upload_limit,
            log_location,
            static_files_url,
            static_file_storage_location,
            uploaded_qps_path,
            library_qps_path,
            server_port,
            cors_allowed_origins,
            paths: Paths::default(),
        })
    }

    /// Processes the environment variables after reading.
    pub fn process(mut self) -> Result<Self, Box<dyn std::error::Error>> {
        self.paths = Paths::new(
            &self.static_files_url,
            &self.static_file_storage_location,
            &self.uploaded_qps_path,
            &self.library_qps_path,
        )?;
        self.log_location = std::path::absolute(self.log_location)?;

        Ok(self)
    }

    /// Returns the JWT signing key
    pub fn get_jwt_key(&self) -> Result<Hmac<Sha256>, InvalidLength> {
        Hmac::new_from_slice(self.jwt_secret.as_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{collections::HashMap, env::VarError, num::ParseIntError};

    const REQUIRED_VARS: [(&str, &str); 8] = [
        ("DB_NAME", "iqps_test"),
        ("DB_HOST", "localhost"),
        ("DB_PORT", "5432"),
        ("DB_USER", "postgres"),
        ("DB_PASSWORD", "secret"),
        ("GH_CLIENT_ID", "client_id"),
        ("JWT_SECRET", "super_secret_jwt_key_123"),
        ("GH_CLIENT_SECRET", "client_secret"),
    ];

    fn parse_test_vars(vars: HashMap<&str, &str>) -> Result<EnvVars, Box<dyn std::error::Error>> {
        EnvVars::parse_with(|key| {
            vars.get(key)
                .map(|value| value.to_string())
                .ok_or(VarError::NotPresent)
        })
    }

    #[test]
    fn parse_succeeds_with_required_vars_and_defaults() {
        let env = parse_test_vars(HashMap::from(REQUIRED_VARS))
            .expect("parse should succeed with required env vars");
        assert_eq!(env.db_name, "iqps_test");
        assert_eq!(env.db_host, "localhost");
        assert_eq!(env.db_port, "5432");
        assert_eq!(env.db_user, "postgres");
        assert_eq!(env.db_password, "secret");
        assert_eq!(env.gh_client_id, "client_id");
        assert_eq!(env.gh_client_secret, "client_secret");
        assert_eq!(env.max_upload_limit, 10);
        assert_eq!(env.log_location, PathBuf::from("./log/application.log"));
        assert_eq!(env.server_port, 8080);
        assert_eq!(
            env.cors_allowed_origins,
            "https://qp.metakgp.org,http://localhost:5173"
        );
        assert!(env.get_jwt_key().is_ok());
    }

    #[test]
    fn parse_respects_optional_overrides() {
        let mut vars = HashMap::from(REQUIRED_VARS);
        vars.extend([
            ("GH_ORG_NAME", "metakgp"),
            ("MAX_UPLOAD_LIMIT", "25"),
            ("SERVER_PORT", "9090"),
            ("CORS_ALLOWED_ORIGINS", "https://example.com"),
        ]);

        let env = parse_test_vars(vars).expect("parse should succeed with overrides");
        assert_eq!(env.gh_org_name, "metakgp");
        assert_eq!(env.max_upload_limit, 25);
        assert_eq!(env.server_port, 9090);
        assert_eq!(env.cors_allowed_origins, "https://example.com");
    }

    #[test]
    fn parse_fails_when_required_var_missing() {
        let mut vars = HashMap::from(REQUIRED_VARS);
        vars.remove("DB_NAME");

        let error = parse_test_vars(vars).err().expect("DB_NAME is required");
        assert_eq!(
            error.downcast_ref::<VarError>(),
            Some(&VarError::NotPresent)
        );
    }

    #[test]
    fn parse_fails_on_invalid_numeric_vars() {
        for key in ["MAX_UPLOAD_LIMIT", "SERVER_PORT"] {
            let mut vars = HashMap::from(REQUIRED_VARS);
            vars.insert(key, "not_a_number");

            let error = parse_test_vars(vars)
                .err()
                .unwrap_or_else(|| panic!("{key} should reject non-numeric input"));
            assert!(error.is::<ParseIntError>());
        }
    }

    #[test]
    fn process_resolves_paths_and_absolute_log_location() {
        let root = tempfile::tempdir().expect("create isolated test directory");
        let uploaded = PathBuf::from("uploaded");
        let library = PathBuf::from("library");
        std::fs::create_dir(root.path().join(&uploaded)).unwrap();
        std::fs::create_dir(root.path().join(&library)).unwrap();

        let mut env = parse_test_vars(HashMap::from(REQUIRED_VARS)).expect("parse should succeed");
        env.static_file_storage_location = root.path().to_path_buf();
        env.uploaded_qps_path = uploaded.clone();
        env.library_qps_path = library;

        let env = env.process().expect("process should succeed");
        assert!(env.log_location.is_absolute());
        assert!(root.path().join(&uploaded).join("unapproved").is_dir());
        assert!(root.path().join(uploaded).join("approved").is_dir());
    }
}
