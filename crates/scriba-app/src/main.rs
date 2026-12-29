#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::process::ExitCode;

use scriba_app::app::{self, Launch, set_language};
use scriba_app::cli::{self, CliError, Invocation, KnownVaults};
use scriba_app::mcp_host::AppHost;
use scriba_app::settings::{Settings, config_dir};
use scriba_app::single_instance::{Request, TooLarge};
use scriba_app::views::{PLUGINS, agents};
use scriba_app::{LOCALES, i18n};
use scriba_mcp::Server;
use scriba_plugin_audio::transcribe;

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    // O processo que transcreve um áudio, aberto pelo próprio Scriba: não lê
    // configuração, não abre janela nem conta como o Scriba aberto.
    if args == [transcribe::COMMAND] {
        return ExitCode::from(transcribe::serve());
    }
    // Antes de tudo: a linha de comando e o MCP usam textos sem abrir janela.
    i18n::add(LOCALES);
    i18n::add(scriba_plugin_community::LOCALES);
    #[cfg(windows)]
    // O servidor MCP usa a entrada e a saída do processo que o lançou (M1).
    if !args.is_empty() && args[0] != "mcp" {
        console::attach();
    }
    // `scriba mcp` não grava nada na pasta de configuração (M1), nem o `.bak`.
    let settings = if args.first().is_some_and(|a| a == "mcp") {
        Settings::read(&config_dir())
    } else {
        Settings::load(&config_dir())
    };
    set_language(settings.appearance.language);
    // Tarefas, Diárias e Agentes não precisam de outro plugin: a escolha basta.
    let plugins = settings.clone();
    let on = move |id: &str| plugins.chosen(id);
    let known = KnownVaults {
        recent: settings.recent_vaults,
        last: settings.last_vault,
    };
    let cwd = std::env::current_dir().unwrap_or_default();
    let code = match cli::parse(args, &cwd, &known) {
        Ok(Invocation::Help) => print(cli::help()),
        Ok(Invocation::Version) => print(cli::version()),
        Ok(Invocation::CheckPlugin(folder)) => match scriba_plugin_community::check(&folder) {
            Ok(ready) => print(ready),
            Err(why) => fail(&CliError::Plugin(why)),
        },
        Ok(Invocation::Launch(request)) => start(request, on),
        Ok(Invocation::Mcp { .. }) if !on(agents::PLUGIN.id) => fail(&CliError::AgentsOff),
        Ok(Invocation::Mcp { vault }) => mcp(vault),
        Err(error) => fail(&error),
    };
    ExitCode::from(code)
}

/// Serve o MCP por stdio até o fim da entrada: sem janela, instância única nem atualizador.
fn mcp(vault: Option<String>) -> u8 {
    let mut server = Server::new(Box::new(AppHost), vault);
    match scriba_mcp::serve(
        std::io::stdin().lock(),
        std::io::stdout().lock(),
        &mut server,
    ) {
        Ok(()) => cli::EXIT_OK as u8,
        Err(error) => {
            eprintln!("scriba: {error}");
            cli::EXIT_ERROR as u8
        }
    }
}

fn print(text: String) -> u8 {
    println!("{text}");
    cli::EXIT_OK as u8
}

fn fail(error: &CliError) -> u8 {
    eprintln!("scriba: {}", error.message());
    error.exit_code() as u8
}

/// Confere o pedido da linha de comando (o de link vai direto) e abre o aplicativo.
fn start(request: Option<Request>, on: impl Fn(&str) -> bool) -> u8 {
    #[cfg(windows)]
    announce_running();
    let from_cli = matches!(&request, Some(Request::Run(external)) if !external.from_link);
    if from_cli
        && let Some(request) = &request
        && let Err(error) = cli::precheck(request, on)
    {
        return fail(&error);
    }
    // Só o app de verdade abre o som do sistema e chama o Git instalado: os
    // testes instalam os deles.
    scriba_plugin_audio::use_system_devices();
    scriba_plugin_git::use_system_git();
    match app::run(Launch { request }, &PLUGINS) {
        Ok(()) => cli::EXIT_OK as u8,
        Err(TooLarge) => fail(&CliError::TooLarge),
    }
}

/// O instalador e o desinstalador (`AppMutex` em `scriba.iss`) pedem para fechar
/// o Scriba enquanto este nome existir. O sistema o libera com o processo.
#[cfg(windows)]
fn announce_running() {
    let name: Vec<u16> = "ScribaRunning\0".encode_utf16().collect();
    // SAFETY: o nome termina em zero e vive até o fim da chamada.
    unsafe {
        windows_sys::Win32::System::Threading::CreateMutexW(std::ptr::null(), 0, name.as_ptr());
    }
}

/// No build de release (subsistema de janela) o processo nasce sem console: com
/// argumentos, usa o do terminal que o chamou para a saída aparecer.
#[cfg(windows)]
mod console {
    use std::os::windows::io::IntoRawHandle;

    use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
    use windows_sys::Win32::System::Console::{
        ATTACH_PARENT_PROCESS, AttachConsole, GetStdHandle, STD_ERROR_HANDLE, STD_OUTPUT_HANDLE,
        SetStdHandle,
    };

    pub fn attach() {
        // SAFETY: chamadas sem ponteiros; o identificador de `CONOUT$` passa a
        // pertencer ao processo, que o mantém até sair.
        unsafe {
            AttachConsole(ATTACH_PARENT_PROCESS);
            for std in [STD_OUTPUT_HANDLE, STD_ERROR_HANDLE] {
                let current = GetStdHandle(std);
                // Um redirecionamento (`> arquivo`) já vem ligado: não mexer.
                if !current.is_null() && current != INVALID_HANDLE_VALUE {
                    continue;
                }
                if let Ok(out) = std::fs::OpenOptions::new().write(true).open("CONOUT$") {
                    SetStdHandle(std, out.into_raw_handle() as _);
                }
            }
        }
    }
}
