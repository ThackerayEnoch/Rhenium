#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompareVerdict {
    Accepted,
    PresentationError,
    WrongAnswer,
}

pub fn compare(actual: &[u8], expected: &[u8], remove_end_blank: bool) -> CompareVerdict {
    let actual = normalize(actual);
    let expected = normalize(expected);
    if actual == expected {
        return CompareVerdict::Accepted;
    }
    if remove_end_blank && trim_trailing_layout(&actual) == trim_trailing_layout(&expected) {
        return CompareVerdict::Accepted;
    }
    if tokens(&actual).eq(tokens(&expected)) {
        CompareVerdict::PresentationError
    } else {
        CompareVerdict::WrongAnswer
    }
}

fn normalize(bytes: &[u8]) -> Vec<u8> {
    let mut result = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'\r' && bytes.get(index + 1) == Some(&b'\n') {
            result.push(b'\n');
            index += 2;
        } else {
            result.push(bytes[index]);
            index += 1;
        }
    }
    result
}
fn trim_trailing_layout(bytes: &[u8]) -> Vec<u8> {
    let mut lines: Vec<Vec<u8>> = bytes
        .split(|byte| *byte == b'\n')
        .map(|line| {
            let end = line
                .iter()
                .rposition(|byte| !matches!(*byte, b' ' | b'\t' | b'\r'))
                .map_or(0, |at| at + 1);
            line[..end].to_vec()
        })
        .collect();
    while lines.last().is_some_and(Vec::is_empty) {
        lines.pop();
    }
    lines
        .into_iter()
        .enumerate()
        .flat_map(|(index, line)| {
            let separator = if index == 0 { None } else { Some(b'\n') };
            separator.into_iter().chain(line)
        })
        .collect()
}
fn tokens(bytes: &[u8]) -> impl Iterator<Item = &[u8]> {
    bytes
        .split(u8::is_ascii_whitespace)
        .filter(|token| !token.is_empty())
}
