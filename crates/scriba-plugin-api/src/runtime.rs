//! A troca de bytes com o Scriba. Quem escreve plugins não precisa daqui.
//!
//! O Scriba pede um espaço a `scriba_alloc`, escreve nele a chamada e a entrega
//! a `scriba_call`, que devolve o endereço da resposta na metade alta e o
//! tamanho na baixa. Os dois espaços são reaproveitados a cada chamada.

use crate::{Answer, Call, Plugin, Reply, Request, Result, answer};

/// Entrega um plugin ao Scriba. Uma vez por crate.
#[macro_export]
macro_rules! plugin {
    ($plugin:ty) => {
        // Fora do WASM, só para o tipo não parecer sem uso.
        #[cfg(not(target_arch = "wasm32"))]
        const _: fn() -> $plugin = ::std::default::Default::default;

        #[cfg(target_arch = "wasm32")]
        const _: () = {
            use ::std::cell::RefCell;

            ::std::thread_local! {
                static PLUGIN: RefCell<Option<$plugin>> = const { RefCell::new(None) };
                static INPUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
                static OUTPUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
            }

            #[unsafe(no_mangle)]
            extern "C" fn scriba_alloc(size: usize) -> *mut u8 {
                INPUT.with_borrow_mut(|input| {
                    input.clear();
                    input.resize(size, 0);
                    input.as_mut_ptr()
                })
            }

            #[unsafe(no_mangle)]
            extern "C" fn scriba_call(_: *const u8, _: usize) -> u64 {
                let input = INPUT.with_borrow_mut(::std::mem::take);
                let reply = PLUGIN.with_borrow_mut(|plugin| {
                    let plugin = plugin.get_or_insert_with(|| {
                        $crate::runtime::report_panics();
                        <$plugin>::default()
                    });
                    $crate::runtime::handle(plugin, &input)
                });
                INPUT.with_borrow_mut(|kept| *kept = input);
                OUTPUT.with_borrow_mut(|output| {
                    *output = reply;
                    (output.as_ptr() as u64) << 32 | output.len() as u64
                })
            }
        };
    };
}

/// Da chamada aos bytes da resposta.
pub fn handle(plugin: &mut impl Plugin, input: &[u8]) -> Vec<u8> {
    let reply = match serde_json::from_slice::<Call>(input) {
        Ok(call) => answer(plugin, &call),
        Err(error) => Reply {
            error: Some(error.to_string()),
            ..Reply::default()
        },
    };
    // Só falha com um mapa de chave que não é texto, e a resposta não tem.
    serde_json::to_vec(&reply).unwrap_or_default()
}

/// Faz uma pane deixar o motivo no registro, antes de o Scriba encerrar tudo.
pub fn report_panics() {
    std::panic::set_hook(Box::new(|info| {
        crate::app::log(&info.to_string()).ok();
    }));
}

/// Faz um pedido e devolve a resposta como veio.
pub fn ask(request: &Request) -> Result<Answer> {
    let bytes = exchange(&serde_json::to_vec(request)?);
    Ok(serde_json::from_slice(&bytes)?)
}

#[cfg(target_arch = "wasm32")]
fn exchange(request: &[u8]) -> Vec<u8> {
    #[link(wasm_import_module = "scriba")]
    unsafe extern "C" {
        /// Faz o pedido e devolve o tamanho da resposta.
        fn host_call(request: *const u8, size: usize) -> usize;
        /// Copia a resposta para `out`, que tem aquele tamanho.
        fn host_read(out: *mut u8);
    }
    // SAFETY: o Scriba lê só `request`, inteiro.
    let size = unsafe { host_call(request.as_ptr(), request.len()) };
    let mut answer = vec![0; size];
    // SAFETY: e escreve só os `size` bytes que acabou de anunciar.
    unsafe { host_read(answer.as_mut_ptr()) };
    answer
}

#[cfg(not(target_arch = "wasm32"))]
fn exchange(request: &[u8]) -> Vec<u8> {
    crate::testing::exchange(request)
}
