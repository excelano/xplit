// Author: David M. Anderson
// Built with AI assistance (Claude, Anthropic)

const QUERY_START: &[u8] = b"\x1bP+q";
const MAX_QUERY_BYTES: usize = 1024;
const CLIPBOARD_NAME: &[u8] = b"4d73";
const CLIPBOARD_VALUE: &[u8] = b"5c455d35323b25703125733b25703225735c303037";

#[derive(Default)]
pub struct Queries {
    held: Vec<u8>,
}

impl Queries {
    pub fn scan(&mut self, output: &[u8]) -> Vec<(usize, Vec<u8>)> {
        let held = std::mem::take(&mut self.held);
        let skipped = held.len();
        let data = [held.as_slice(), output].concat();
        let mut answers = Vec::new();
        let mut done = 0;
        while let Some(found) = find(&data[done..], QUERY_START) {
            let start = done + found;
            let body = start + QUERY_START.len();
            match end_of(&data[body..]) {
                End::Incomplete => {
                    if data.len() - start <= MAX_QUERY_BYTES {
                        self.held = data[start..].to_vec();
                    }
                    return answers;
                }
                End::Abandoned(at) => done = body + at,
                End::Complete(at, len) => {
                    done = body + at + len;
                    answers.push((done - skipped, reply(&data[body..body + at])));
                }
            }
        }
        let tail = &data[done..];
        if let Some(keep) = (1..QUERY_START.len())
            .rev()
            .find(|&n| tail.ends_with(&QUERY_START[..n]))
        {
            self.held = tail[tail.len() - keep..].to_vec();
        }
        answers
    }
}

enum End {
    Incomplete,
    Abandoned(usize),
    Complete(usize, usize),
}

fn end_of(body: &[u8]) -> End {
    let Some(at) = body.iter().position(|&b| b == 0x07 || b == 0x1b) else {
        return End::Incomplete;
    };
    match (body[at], body.get(at + 1)) {
        (0x07, _) => End::Complete(at, 1),
        (_, None) => End::Incomplete,
        (_, Some(b'\\')) => End::Complete(at, 2),
        _ => End::Abandoned(at),
    }
}

fn reply(names: &[u8]) -> Vec<u8> {
    let mut reply = Vec::new();
    for name in names.split(|&b| b == b';') {
        if name.is_empty() || !name.iter().all(u8::is_ascii_hexdigit) {
            continue;
        }
        if name.eq_ignore_ascii_case(CLIPBOARD_NAME) {
            reply.extend_from_slice(b"\x1bP1+r");
            reply.extend_from_slice(name);
            reply.push(b'=');
            reply.extend_from_slice(CLIPBOARD_VALUE);
        } else {
            reply.extend_from_slice(b"\x1bP0+r");
            reply.extend_from_slice(name);
        }
        reply.extend_from_slice(b"\x1b\\");
    }
    reply
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(name: &str) -> Vec<u8> {
        format!(
            "\x1bP1+r{name}={}\x1b\\",
            std::str::from_utf8(CLIPBOARD_VALUE).unwrap()
        )
        .into_bytes()
    }

    #[test]
    fn the_clipboard_value_is_tmux_ms_entry() {
        let decoded: Vec<u8> = CLIPBOARD_VALUE
            .chunks(2)
            .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
            .collect();
        assert_eq!(decoded, b"\\E]52;%p1%s;%p2%s\\007");
    }

    #[test]
    fn answers_ms_and_refuses_other_names() {
        let answers = Queries::default().scan(b"ab\x1bP+q4d73;5463\x1b\\cd");
        let expected = [found("4d73"), b"\x1bP0+r5463\x1b\\".to_vec()].concat();
        assert_eq!(answers, vec![(17, expected)]);
    }

    #[test]
    fn accepts_a_bel_terminator_and_any_hex_case() {
        let answers = Queries::default().scan(b"\x1bP+q4D73\x07");
        assert_eq!(answers, vec![(9, found("4D73"))]);
    }

    #[test]
    fn answers_a_query_split_anywhere_across_reads() {
        let output = b"x\x1bP+q4d73\x1b\\y";
        for split in 0..=output.len() {
            let mut queries = Queries::default();
            let mut answers = queries.scan(&output[..split]);
            answers.extend(
                queries
                    .scan(&output[split..])
                    .into_iter()
                    .map(|(end, reply)| (end + split, reply)),
            );
            assert_eq!(answers, vec![(11, found("4d73"))], "split at {split}");
        }
    }

    #[test]
    fn ignores_abandoned_oversized_and_malformed_queries() {
        let mut queries = Queries::default();
        let answers = queries.scan(b"\x1bP+q4d73\x1b[0m\x1bP+q4d73\x1b\\");
        assert_eq!(answers, vec![(22, found("4d73"))]);
        let mut long = b"\x1bP+q".to_vec();
        long.resize(MAX_QUERY_BYTES + 1, b'a');
        assert!(queries.scan(&long).is_empty());
        assert!(queries.scan(b"\x1b\\").is_empty());
        assert_eq!(queries.scan(b"\x1bP+qzz\x1b\\"), vec![(8, Vec::new())]);
    }
}
