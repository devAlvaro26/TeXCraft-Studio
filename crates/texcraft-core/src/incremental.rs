use std::collections::BTreeSet;

/// Extracts unique external source dependency paths from a `latexmk` `.fdb_latexmk` file.
///
/// Generated intermediates inside a rule carry a non-empty producer rule name or appear
/// under `(generated)` without metadata, so only lines ending with `""` are returned.
pub fn fdb_source_dependencies(fdb: &str) -> Vec<String> {
    let mut seen = BTreeSet::new();
    let mut dependencies = Vec::new();
    for line in fdb.lines() {
        if let Some((path, _)) = parse_source_dependency_line(line)
            && seen.insert(path)
        {
            dependencies.push(path.to_owned());
        }
    }
    dependencies
}

/// Resets cached metadata for the given dependency paths inside a `.fdb_latexmk` file.
///
/// `latexmk` skips recomputing MD5 checksums when integer mtime and byte size match the
/// cached record. Zeroing only the changed entries forces `latexmk` to rerun dependent
/// rules without touching the user's source files or invalidating unrelated rules.
pub fn invalidate_fdb_dependencies(fdb: &str, changed: &[&str]) -> String {
    if changed.is_empty() {
        return fdb.to_owned();
    }
    let changed: BTreeSet<&str> = changed.iter().copied().collect();
    let mut output = String::with_capacity(fdb.len());
    for segment in fdb.split_inclusive('\n') {
        let (line, ending) = match segment.strip_suffix("\r\n") {
            Some(stripped) => (stripped, "\r\n"),
            None => match segment.strip_suffix('\n') {
                Some(stripped) => (stripped, "\n"),
                None => (segment, ""),
            },
        };
        if let Some((path, _)) = parse_source_dependency_line(line)
            && changed.contains(path)
        {
            output.push_str("  \"");
            output.push_str(path);
            output.push_str("\" 0 0 00000000000000000000000000000000 \"\"");
            output.push_str(ending);
        } else {
            output.push_str(segment);
        }
    }
    output
}

/// Returns whether the `.fdb_latexmk` database includes a `makeindex` rule.
pub fn fdb_uses_makeindex(fdb: &str) -> bool {
    fdb.lines()
        .any(|line| line.trim_start().starts_with("[\"makeindex "))
}

/// Counts how many rule executions `latexmk` reported in its console output.
pub fn latexmk_rule_runs(console: &str) -> u32 {
    console
        .lines()
        .filter(|line| line.trim_start().starts_with("Latexmk: applying rule '"))
        .count()
        .try_into()
        .unwrap_or(u32::MAX)
}

fn parse_source_dependency_line(line: &str) -> Option<(&str, &str)> {
    let rest = line.strip_prefix("  \"")?;
    let rest = rest.strip_suffix(" \"\"")?;
    let (path, meta) = rest.rsplit_once("\" ")?;
    if path.is_empty() {
        return None;
    }
    let mut fields = meta.split_ascii_whitespace();
    let mtime = fields.next()?;
    let size = fields.next()?;
    let digest = fields.next()?;
    if fields.next().is_some()
        || !mtime.bytes().all(|b| b.is_ascii_digit() || b == b'.')
        || !size.bytes().all(|b| b.is_ascii_digit())
        || digest.is_empty()
        || !digest.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return None;
    }
    Some((path, meta))
}

/// Streaming FIPS 180-4 SHA-256 hasher with no external dependencies.
#[derive(Clone)]
pub struct Sha256 {
    state: [u32; 8],
    buffer: [u8; 64],
    buffered: usize,
    total_bytes: u64,
}

impl Default for Sha256 {
    fn default() -> Self {
        Self::new()
    }
}

impl Sha256 {
    const H0: [u32; 8] = [
        0x6a09_e667,
        0xbb67_ae85,
        0x3c6e_f372,
        0xa54f_f53a,
        0x510e_527f,
        0x9b05_688c,
        0x1f83_d9ab,
        0x5be0_cd19,
    ];

    const K: [u32; 64] = [
        0x428a_2f98,
        0x7137_4491,
        0xb5c0_fbcf,
        0xe9b5_dba5,
        0x3956_c25b,
        0x59f1_11f1,
        0x923f_82a4,
        0xab1c_5ed5,
        0xd807_aa98,
        0x1283_5b01,
        0x2431_85be,
        0x550c_7dc3,
        0x72be_5d74,
        0x80de_b1fe,
        0x9bdc_06a7,
        0xc19b_f174,
        0xe49b_69c1,
        0xefbe_4786,
        0x0fc1_9dc6,
        0x240c_a1cc,
        0x2de9_2c6f,
        0x4a74_84aa,
        0x5cb0_a9dc,
        0x76f9_88da,
        0x983e_5152,
        0xa831_c66d,
        0xb003_27c8,
        0xbf59_7fc7,
        0xc6e0_0bf3,
        0xd5a7_9147,
        0x06ca_6351,
        0x1429_2967,
        0x27b7_0a85,
        0x2e1b_2138,
        0x4d2c_6dfc,
        0x5338_0d13,
        0x650a_7354,
        0x766a_0abb,
        0x81c2_c92e,
        0x9272_2c85,
        0xa2bf_e8a1,
        0xa81a_664b,
        0xc24b_8b70,
        0xc76c_51a3,
        0xd192_e819,
        0xd699_0624,
        0xf40e_3585,
        0x106a_a070,
        0x19a4_c116,
        0x1e37_6c08,
        0x2748_774c,
        0x34b0_bcb5,
        0x391c_0cb3,
        0x4ed8_aa4a,
        0x5b9c_ca4f,
        0x682e_6ff3,
        0x748f_82ee,
        0x78a5_636f,
        0x84c8_7814,
        0x8cc7_0208,
        0x90be_fffa,
        0xa450_6ceb,
        0xbef9_a3f7,
        0xc671_78f2,
    ];

    pub fn new() -> Self {
        Self {
            state: Self::H0,
            buffer: [0; 64],
            buffered: 0,
            total_bytes: 0,
        }
    }

    pub fn update(&mut self, mut data: &[u8]) {
        self.total_bytes = self.total_bytes.wrapping_add(data.len() as u64);
        if self.buffered > 0 {
            let take = (64 - self.buffered).min(data.len());
            self.buffer[self.buffered..self.buffered + take].copy_from_slice(&data[..take]);
            self.buffered += take;
            data = &data[take..];
            if self.buffered == 64 {
                let block = self.buffer;
                self.compress(&block);
                self.buffered = 0;
            }
        }
        while data.len() >= 64 {
            let (chunk, rest) = data.split_at(64);
            let mut block = [0u8; 64];
            block.copy_from_slice(chunk);
            self.compress(&block);
            data = rest;
        }
        if !data.is_empty() {
            self.buffer[..data.len()].copy_from_slice(data);
            self.buffered = data.len();
        }
    }

    pub fn finish(mut self) -> [u8; 32] {
        let bit_len = self.total_bytes.wrapping_mul(8);
        self.buffer[self.buffered] = 0x80;
        self.buffered += 1;
        if self.buffered > 56 {
            self.buffer[self.buffered..].fill(0);
            let block = self.buffer;
            self.compress(&block);
            self.buffered = 0;
        }
        self.buffer[self.buffered..56].fill(0);
        self.buffer[56..64].copy_from_slice(&bit_len.to_be_bytes());
        let block = self.buffer;
        self.compress(&block);
        let mut digest = [0u8; 32];
        let (slots, _) = digest.as_chunks_mut::<4>();
        for (word, slot) in self.state.iter().zip(slots) {
            *slot = word.to_be_bytes();
        }
        digest
    }

    fn compress(&mut self, block: &[u8; 64]) {
        let mut w = [0u32; 64];
        let (chunks, _) = block.as_chunks::<4>();
        for (slot, chunk) in w.iter_mut().zip(chunks) {
            *slot = u32::from_be_bytes(*chunk);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = self.state;
        for (&k, &word) in Self::K.iter().zip(&w) {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = h
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(k)
                .wrapping_add(word);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);

            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        for (slot, delta) in self.state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
            *slot = slot.wrapping_add(delta);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_FDB: &str = concat!(
        "# Fdb version 4\r\n",
        "[\"bibtex /tmp/out/main\"] 1700.1 \"/tmp/out/main.aux\" \"/tmp/out/main.bbl\" \"/tmp/out/main\" 1700.2 0\r\n",
        "  \"./sources/library.bib\" 1700 225 1fd57b8aed3d628a904394c39df1e96b \"\"\r\n",
        "  \"/tmp/out/main.aux\" 1700 120 a1b2c3d4e5f60718293a4b5c6d7e8f90 \"pdflatex\"\r\n",
        "  (generated)\r\n",
        "  \"/tmp/out/main.bbl\"\r\n",
        "[\"makeindex /tmp/out/main.idx\"] 1700.3 \"/tmp/out/main.idx\" \"/tmp/out/main.ind\" \"/tmp/out/main\" 1700.4 0\r\n",
        "  \"/tmp/out/main.idx\" 1700 76 cb4e9c13ec30679e86c0b7194b4e4c53 \"pdflatex\"\r\n",
        "[\"pdflatex\"] 1700.5 \"main.tex\" \"/tmp/out/main.pdf\" \"main\" 1700.6 0\r\n",
        "  \"/tmp/out/main.bbl\" 1700 232 ce1fc4c8d461cc5454494860dc3726a0 \"bibtex /tmp/out/main\"\r\n",
        "  \"chapters/signal.tex\" 1700 324 87973d5d9cc69993d36cdd6b27f2a471 \"\"\r\n",
        "  \"figures/wave.png\" 1700 15080 3a71cb3a8a3982eff7a1fde52a02d726 \"\"\r\n",
        "  \"main.tex\" 1700 328 3fb15daebf016698c7cd1502755550a6 \"\"\r\n",
        "  \"chapters/signal.tex\" 1700 324 87973d5d9cc69993d36cdd6b27f2a471 \"\"\r\n",
        "  (generated)\r\n",
        "  \"/tmp/out/main.pdf\"\r\n",
    );

    #[test]
    fn extracts_unique_external_dependencies_and_detects_makeindex() {
        assert_eq!(
            fdb_source_dependencies(SAMPLE_FDB),
            vec![
                "./sources/library.bib",
                "chapters/signal.tex",
                "figures/wave.png",
                "main.tex",
            ]
        );
        assert!(fdb_uses_makeindex(SAMPLE_FDB));
        assert!(!fdb_uses_makeindex("[\"pdflatex\"] 1.0 \"main.tex\"\n"));
    }

    #[test]
    fn invalidates_only_selected_dependencies_and_preserves_line_endings() {
        let updated = invalidate_fdb_dependencies(SAMPLE_FDB, &["./sources/library.bib"]);
        assert!(
            updated.contains(
                "  \"./sources/library.bib\" 0 0 00000000000000000000000000000000 \"\"\r\n"
            )
        );
        assert!(updated.contains(
            "  \"chapters/signal.tex\" 1700 324 87973d5d9cc69993d36cdd6b27f2a471 \"\"\r\n"
        ));
        assert!(updated.contains(
            "  \"/tmp/out/main.bbl\" 1700 232 ce1fc4c8d461cc5454494860dc3726a0 \"bibtex /tmp/out/main\"\r\n"
        ));
        assert_eq!(invalidate_fdb_dependencies(SAMPLE_FDB, &[]), SAMPLE_FDB);
    }

    #[test]
    fn counts_latexmk_rule_applications() {
        let cold = concat!(
            "Latexmk: applying rule 'pdflatex'...\n",
            "Latexmk: applying rule 'bibtex /tmp/out/main'...\n",
            "Latexmk: applying rule 'pdflatex'...\n",
        );
        assert_eq!(latexmk_rule_runs(cold), 3);
        assert_eq!(
            latexmk_rule_runs("Latexmk: Nothing to do for 'main.tex'.\n"),
            0
        );
    }

    #[test]
    fn sha256_matches_standard_fips_180_4_vectors() {
        fn hex(input: &[u8], chunk: usize) -> String {
            let mut hasher = Sha256::new();
            for part in input.chunks(chunk.max(1)) {
                hasher.update(part);
            }
            hasher
                .finish()
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect()
        }
        assert_eq!(
            hex(b"", 1),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            hex(b"abc", 1),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            hex(
                b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq",
                7
            ),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
    }
}
