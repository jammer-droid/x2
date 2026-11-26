//! 모든 프로세스가 같은 형식으로 남기는 로그. 줄마다 프로세스 이름이 앞에 붙는다.

use std::fmt;
use std::io::IsTerminal;

use tracing::{Event, Subscriber};
use tracing_subscriber::fmt::format::{Format, Writer};
use tracing_subscriber::fmt::{FmtContext, FormatEvent, FormatFields};
use tracing_subscriber::registry::LookupSpan;

use crate::config::HostConfig;

/// 전역 subscriber를 설치한다. 프로세스에서 한 번만 부른다.
pub(crate) fn init(host: &HostConfig) {
    let ansi = std::io::stdout().is_terminal();
    tracing_subscriber::fmt()
        .with_max_level(host.log_level)
        .with_ansi(ansi)
        .event_format(WithProcess {
            name: host.name.clone(),
            inner: Format::default().with_ansi(ansi),
        })
        .init();
}

struct WithProcess {
    name: String,
    inner: Format,
}

impl<S, N> FormatEvent<S, N> for WithProcess
where
    S: Subscriber + for<'a> LookupSpan<'a>,
    N: for<'a> FormatFields<'a> + 'static,
{
    fn format_event(
        &self,
        ctx: &FmtContext<'_, S, N>,
        mut writer: Writer<'_>,
        event: &Event<'_>,
    ) -> fmt::Result {
        write!(writer, "[{}] ", self.name)?;
        self.inner.format_event(ctx, writer, event)
    }
}
