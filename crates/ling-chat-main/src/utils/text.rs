//! 通用文本处理辅助。

/// 按行切分文本，去掉每行首尾空白并跳过空行。
pub fn split_text_lines(text: &str) -> Vec<&str> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect()
}
