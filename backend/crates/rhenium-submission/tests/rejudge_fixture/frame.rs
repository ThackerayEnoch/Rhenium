use rhenium_core::SubmissionId;
use serde::Deserialize;
use std::io;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

#[derive(Deserialize)]
struct TaskId {
    submit_id: SubmissionId,
}

pub(super) struct Frame {
    header: [u8; 7],
    body: Vec<u8>,
}

impl Frame {
    pub(super) async fn read(reader: &mut (impl AsyncRead + Unpin)) -> io::Result<Option<Self>> {
        let mut header = [0; 7];
        if reader.read(&mut header[..1]).await? == 0 {
            return Ok(None);
        }
        reader.read_exact(&mut header[1..]).await?;
        let size = u32::from_be_bytes([header[3], header[4], header[5], header[6]]) as usize;
        if size > 1024 * 1024 {
            return Err(io::Error::other("unexpected oversized fixture frame"));
        }
        let mut body = vec![0; size + 1];
        reader.read_exact(&mut body).await?;
        Ok(Some(Self { header, body }))
    }

    pub(super) async fn write(&self, writer: &mut (impl AsyncWrite + Unpin)) -> io::Result<()> {
        writer.write_all(&self.header).await?;
        writer.write_all(&self.body).await
    }

    pub(super) fn channel(&self) -> u16 {
        u16::from_be_bytes([self.header[1], self.header[2]])
    }

    pub(super) fn method(&self) -> Option<(u16, u16)> {
        if self.header[0] != 1 {
            return None;
        }
        let [a, b, c, d] = self.body.get(..4)?.try_into().ok()?;
        Some((u16::from_be_bytes([a, b]), u16::from_be_bytes([c, d])))
    }

    pub(super) fn ack_tag(&self) -> Option<u64> {
        if self.method() != Some((60, 80)) {
            return None;
        }
        Some(u64::from_be_bytes(self.body.get(4..12)?.try_into().ok()?))
    }

    pub(super) fn limit_to_first_ack(&mut self) {
        if let Some(fields) = self.body.get_mut(4..13) {
            fields[..8].copy_from_slice(&1_u64.to_be_bytes());
            fields[8] = 0;
        }
    }

    pub(super) fn task_id(&self) -> Option<SubmissionId> {
        if self.header[0] != 3 {
            return None;
        }
        let body = self.body.get(..self.body.len().checked_sub(1)?)?;
        serde_json::from_slice::<TaskId>(body)
            .ok()
            .map(|task| task.submit_id)
    }
}
