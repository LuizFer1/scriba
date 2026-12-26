//! A unidade de recuo do editor: uma tabulação ou `n` espaços.

/// Largura, em espaços, que Shift+Tab tira quando o recuo é por tabulação.
const TAB_WIDTH: usize = 4;

/// O que Tab insere: `None` é uma tabulação, `Some(n)` são `n` espaços.
pub fn unit(spaces: Option<usize>) -> String {
    spaces.map_or_else(|| "\t".to_owned(), |n| " ".repeat(n))
}

/// Quantos bytes Shift+Tab tira do começo de `line`: uma tabulação, ou até
/// uma unidade de espaços.
pub fn removable(line: &str, spaces: Option<usize>) -> usize {
    if line.starts_with('\t') {
        return 1;
    }
    let width = spaces.unwrap_or(TAB_WIDTH);
    line.bytes().take(width).take_while(|&b| b == b' ').count()
}
