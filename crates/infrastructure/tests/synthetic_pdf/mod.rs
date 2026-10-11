use std::io::Read;

pub enum Part {
    Bytes(Vec<u8>),
    Filler(u64),
}

pub struct SyntheticPdf {
    parts: Vec<Part>,
    part_index: usize,
    part_offset: u64,
    pub largest_read_request: usize,
    pub bytes_served: u64,
}

impl SyntheticPdf {
    pub fn new(parts: Vec<Part>) -> Self {
        Self {
            parts,
            part_index: 0,
            part_offset: 0,
            largest_read_request: 0,
            bytes_served: 0,
        }
    }

    pub fn total_len(&self) -> u64 {
        self.parts
            .iter()
            .map(|part| match part {
                Part::Bytes(bytes) => bytes.len() as u64,
                Part::Filler(len) => *len,
            })
            .sum()
    }
}

const FILLER_ALPHABET: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789 \n";

impl Read for SyntheticPdf {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.largest_read_request = self.largest_read_request.max(buf.len());
        let mut written = 0;
        while written < buf.len() && self.part_index < self.parts.len() {
            let remaining_in_part = match &self.parts[self.part_index] {
                Part::Bytes(bytes) => bytes.len() as u64 - self.part_offset,
                Part::Filler(len) => len - self.part_offset,
            };
            if remaining_in_part == 0 {
                self.part_index += 1;
                self.part_offset = 0;
                continue;
            }
            let take = remaining_in_part.min((buf.len() - written) as u64) as usize;
            let target = &mut buf[written..written + take];
            match &self.parts[self.part_index] {
                Part::Bytes(bytes) => {
                    let start = self.part_offset as usize;
                    target.copy_from_slice(&bytes[start..start + take]);
                }
                Part::Filler(_) => {
                    for (index, byte) in target.iter_mut().enumerate() {
                        let position = self.part_offset as usize + index;
                        *byte = FILLER_ALPHABET[position % FILLER_ALPHABET.len()];
                    }
                }
            }
            self.part_offset += take as u64;
            written += take;
        }
        self.bytes_served += written as u64;
        Ok(written)
    }
}
