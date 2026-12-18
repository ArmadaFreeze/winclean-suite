use thiserror::Error;

#[derive(Debug, Error)]
pub enum CoreError {
    #[error("operation non autorisee par la politique de securite : {0}")]
    PolicyViolation(String),
    #[error("echec d'execution de {program} : {source}")]
    CommandFailed {
        program: String,
        #[source]
        source: std::io::Error,
    },
    #[error("erreur d'entree/sortie : {0}")]
    Io(#[from] std::io::Error),
    #[error("erreur de serialisation : {0}")]
    Serialization(#[from] serde_json::Error),
    #[error("argument invalide : {0}")]
    InvalidArgument(String),
    #[error("source de reference invalide : {0}")]
    InvalidSource(String),
    #[error("mise a jour invalide : {0}")]
    InvalidUpdate(String),
}
