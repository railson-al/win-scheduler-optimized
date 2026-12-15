//! Texts of the execution and log screen (`views/log_view.rs`). Add a `Text` variant and its pt-BR line
//! for every string the screen shows; common words (Copy, Stop...) are in `super::Text`.
//!
//! Texts with a value in them carry a `{name}` placeholder that the screen fills in.

use super::Lang;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Text {
    Title,
    NoExecutionOpen,
    Back,
    Loading,
    NotFound,
    /// A field with no value yet (not started, not finished, no exit code).
    NoValue,

    // Header.
    Trigger,
    ScheduledFor,
    Started,
    Finished,
    Duration,
    ExitCode,
    LogSize,
    FailureReason,
    LogTruncated,
    /// The collapsible block with the secondary facts of the execution.
    Details,

    // Following the log.
    Live,
    Complete,
    RetryFollowing,

    // Actions.
    ExportToFile,
    /// Hover help of "Copiar": what it copies.
    CopyHint,
    /// Hover help of "Exportar…": what it writes.
    ExportHint,
    /// The right-click menu of a line.
    CopyLine,
    ExportPending,
    FileFilterLog,
    /// `{count}` lines left the screen.
    DroppedLines,
    /// `{path}` and `{size}`.
    Exported,
    /// `{reason}`.
    ExportFailed,

    // Filters.
    ShowOutput,
    ShowErrors,
    ShowMeta,
    Search,
    SearchHint,
    ClearSearch,

    // The body.
    NoLines,
    NoLinesMatch,
    /// `{query}`.
    NoLinesSearch,
    /// The button that goes back to the newest line.
    GoToEnd,
    /// `{count}` lines arrived while the user was reading above.
    GoToEndNew,
    GoToEndNewOne,

    // The footer.
    LineOne,
    /// `{count}`.
    Lines,
    /// `{shown}` and `{total}`.
    LinesOf,
    ErrorOne,
    /// `{count}`.
    Errors,
    /// `{count}` lines left the screen; the search covers only what is left.
    DroppedShort,
    DroppedSearch,

    /// The start of a suggested file name, when the task has no usable name.
    DefaultFileName,
}

pub fn text(lang: Lang, key: Text) -> &'static str {
    match lang {
        Lang::PtBr => pt_br(key),
    }
}

/// [`text`] in the default language.
pub fn t(key: Text) -> &'static str {
    text(Lang::default(), key)
}

fn pt_br(key: Text) -> &'static str {
    match key {
        Text::Title => "Execução",
        Text::NoExecutionOpen => "Nenhuma execução aberta.",
        Text::Back => "Voltar",
        Text::Loading => "Carregando…",
        Text::NotFound => "Execução não encontrada.",
        Text::NoValue => "—",

        Text::Trigger => "Gatilho",
        Text::ScheduledFor => "Agendada para",
        Text::Started => "Início",
        Text::Finished => "Fim",
        Text::Duration => "Duração",
        Text::ExitCode => "Código de saída",
        Text::LogSize => "Tamanho do log",
        Text::FailureReason => "Motivo da falha",
        Text::LogTruncated => "O log foi truncado pelo limite de tamanho.",
        Text::Details => "Detalhes",

        Text::Live => "acompanhando ao vivo",
        Text::Complete => "log completo",
        Text::RetryFollowing => "Tentar de novo",

        Text::ExportToFile => "Exportar…",
        Text::CopyHint => "Copia as linhas mostradas, de acordo com os filtros e a busca.",
        Text::ExportHint => "Salva o log completo da execução, sem filtros.",
        Text::CopyLine => "Copiar linha",
        Text::ExportPending => "Escolha onde salvar o arquivo…",
        Text::FileFilterLog => "Arquivo de log",
        Text::DroppedLines => {
            "As {count} primeiras linhas saíram da tela para poupar memória; o log completo está no arquivo (use Exportar)."
        }
        Text::Exported => "Exportado para {path} ({size})",
        Text::ExportFailed => "Não foi possível exportar: {reason}",

        Text::ShowOutput => "Saída",
        Text::ShowErrors => "Erros",
        Text::ShowMeta => "WinSchedulerOptimized",
        Text::Search => "Buscar",
        Text::SearchHint => "Filtrar linhas (Ctrl+F)",
        Text::ClearSearch => "Limpar",

        Text::NoLines => "Ainda não há linhas.",
        Text::NoLinesMatch => "Nenhuma linha com os filtros escolhidos.",
        Text::NoLinesSearch => "Nenhuma linha contém “{query}”.",
        Text::GoToEnd => "Ir para o fim",
        Text::GoToEndNew => "Ir para o fim ({count} novas)",
        Text::GoToEndNewOne => "Ir para o fim (1 nova)",

        Text::LineOne => "1 linha",
        Text::Lines => "{count} linhas",
        Text::LinesOf => "{shown} de {total} linhas",
        Text::ErrorOne => "1 erro",
        Text::Errors => "{count} erros",
        Text::DroppedShort => "{count} linhas antigas fora da tela",
        Text::DroppedSearch => "{count} linhas antigas fora da tela; a busca cobre só as demais",

        Text::DefaultFileName => "execucao",
    }
}
