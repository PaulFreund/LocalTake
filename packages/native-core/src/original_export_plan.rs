use super::*;
pub(super) struct Group {
    pub track: usize,
    pub parts: Vec<usize>,
    pub start: u64,
    pub frames: u64,
}
pub(super) fn groups(report: &Report) -> Result<Vec<Group>> {
    let mut groups = Vec::<Group>::new();
    for (index, track) in report
        .tracks
        .iter()
        .enumerate()
        .filter(|(_, t)| t.kind == Kind::Audio)
    {
        track.validate(&report.recording)?;
        let limit = (u64::from(u32::MAX) - 48) / (u64::from(track.channels.unwrap()) * 4);
        let mut prior: Option<(u32, u64)> = None;
        let mut active: Option<usize> = None;
        for (i, s) in report
            .segments
            .iter()
            .enumerate()
            .filter(|(_, s)| s.track_id == track.track_id && s.epoch_id == track.epoch_id)
        {
            let start = s.sample_start.ok_or(Error::Invalid)?;
            let frames = s
                .sample_count
                .filter(|n| *n > 0 && *n <= limit)
                .ok_or(Error::Limit)?;
            let end = start.checked_add(frames).ok_or(Error::Limit)?;
            if prior.is_some_and(|(_, end)| start < end) {
                return Err(Error::Conflict);
            }
            let continuous = prior
                .is_some_and(|(seq, end)| seq.checked_add(1) == Some(s.sequence) && end == start);
            if !continuous || active.is_some_and(|n| groups[n].frames + frames > limit) {
                active = None;
            }
            let n = *active.get_or_insert_with(|| {
                groups.push(Group {
                    track: index,
                    parts: Vec::new(),
                    start,
                    frames: 0,
                });
                groups.len() - 1
            });
            groups[n].parts.push(i);
            groups[n].frames += frames;
            prior = Some((s.sequence, end));
        }
    }
    Ok(groups)
}
