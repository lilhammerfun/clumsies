use super::*;
use crate::personal::{observation::SourceAccess, tests::input};

#[tokio::test]
async fn vectors_may_reorder_authorized_evidence_but_cannot_add_unapproved_or_stale_sources() {
    let dir = tempfile::tempdir().unwrap();
    let db = Store::open(dir.path(), Id::new_v4()).await.unwrap();
    let mut settings = db.settings().await.unwrap();
    settings.values.hosts.push("test".into());
    db.configure(settings.version, settings.values)
        .await
        .unwrap();
    let say = |id: &str| {
        db.observe(
            input(
                id,
                "1",
                Actor::User,
                "Review the latency of Orchid on this device.",
            ),
            SourceAccess::Host,
            None,
        )
    };
    let private = say("prior-to-grant").await.unwrap();
    let scope = Id::new_v4();
    let grant = clumsies_bridge::settings::ExtractionGrant {
        scope,
        credential: None,
        enabled: true,
    };
    db.set_extraction(
        db.settings().await.unwrap().version,
        Some(grant),
        store::History::default(),
    )
    .await
    .unwrap();
    let mut episodes = vec![];
    for session in ["alpha", "beta"] {
        let receipt = say(session).await.unwrap();
        episodes.push((receipt.event, receipt.experience));
        db.write(move |tx| {
            let job = select(tx, scope)?.unwrap();
            assert_eq!(job.event, receipt.event);
            finish(tx, job, Some(vec![]))
        })
        .await
        .unwrap();
    }
    let primary = say("latest").await.unwrap();
    db.read(move |tx| {
        let job = select(tx, scope)?.unwrap();
        let events = |job: Job| job.materials.iter().map(|m| m.id).collect::<Vec<_>>();
        let normal = events(related(tx, job.clone(), &[])?.unwrap());
        assert_eq!(normal.len(), 3);
        assert_eq!(normal[0], primary.event);
        assert!(!normal.contains(&private.event));
        let (_, second) = episodes
            .iter()
            .find(|(event, _)| *event == normal[2])
            .unwrap();
        let hint = |doc: clumsies_memory::record::Document| Candidate {
            id: doc.id,
            version: doc.version,
            score: 1.,
            neighbor: false,
        };
        let private_hint = hint(store::get(tx, private.experience)?);
        let other = hint(store::get(tx, *second)?);
        let reordered = events(related(tx, job.clone(), &[private_hint, other])?.unwrap());
        assert_eq!(reordered, [primary.event, normal[2], normal[1]]);
        let obsolete = Candidate {
            version: Id::new_v4(),
            ..other
        };
        assert_eq!(events(related(tx, job, &[obsolete])?.unwrap()), normal);
        Ok(())
    })
    .await
    .unwrap();
}
