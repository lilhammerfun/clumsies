//! Only a verified, retained byte sequence can be shown as a quotation.
use super::{Error, Result, RuleError, Store, store};
use clumsies_bridge::{
    api::SourceRequest,
    library::{Availability, SourcePage},
};
use clumsies_memory::{
    Id,
    experience::{Coverage, original_id},
    record::Fact,
};

pub(super) fn availability(coverage: Coverage, version: Option<Id>) -> Availability {
    match (coverage, version) {
        (Coverage::Discarded, _) => Availability::Discarded,
        (Coverage::NotCollected, _) => Availability::NotCollected,
        (_, None) => Availability::NotOnDevice,
        (Coverage::Full, _) => Availability::Full,
        (Coverage::Partial, _) => Availability::Partial,
    }
}

impl Store {
    pub async fn source(&self, request: SourceRequest) -> Result<SourcePage> {
        const CHARS: usize = 4096;
        self.read(move |tx| {
            let event = request.event;
            let Fact::Observation(o) = store::get(tx, event)?.fact else {
                return Err(Error::Missing);
            };
            let mut page = SourcePage {
                event,
                version: None,
                availability: availability(o.coverage, None),
                text: None,
                next: None,
            };
            if !matches!(o.coverage, Coverage::Full | Coverage::Partial) {
                return Ok(page);
            }
            let doc = match store::fetch(tx, original_id(event)) {
                Ok(Some(doc)) => doc,
                Ok(None) => return Ok(page),
                Err(Error::Integrity) => {
                    page.availability = Availability::Damaged;
                    return Ok(page);
                }
                Err(err) => return Err(err),
            };
            let Fact::Original(original) = doc.fact else {
                page.availability = Availability::Discarded;
                return Ok(page);
            };
            if original.observation != event || original.experience != o.experience {
                return Err(Error::Integrity);
            }
            if request.version.is_some_and(|v| doc.version != v)
                || (request.offset > 0 && request.version.is_none())
            {
                return Err(RuleError::StaleRevision.into());
            }
            let mut chars = original.text.chars().skip(request.offset as usize);
            let text: String = chars.by_ref().take(CHARS).collect();
            page.next = chars
                .next()
                .map(|_| request.offset.saturating_add(CHARS as u32));
            page.text = Some(text);
            page.version = Some(doc.version);
            page.availability = availability(o.coverage, page.version);
            Ok(page)
        })
        .await
    }
}
