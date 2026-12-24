use super::*;
use crate::personal::observation::SourceAccess;
use clumsies_memory::{
    experience::{Actor, ObservationInput, Source, episode_id, original_id},
    record::Fact,
};

fn input() -> ObservationInput {
    ObservationInput {
        project: None,
        source: Source {
            host: "test".into(),
            session: "s".into(),
            event: "1".into(),
        },
        actor: Actor::User,
        text: "查看红色标签的排列顺序".into(),
        occurred_at: None,
        response_to: None,
        experience: None,
        recall_id: None,
        partial: false,
    }
}

#[tokio::test]
async fn known_cues_and_retained_sources_must_be_confirmed() {
    let dir = tempfile::tempdir().unwrap();
    let db = Store::open(dir.path(), Id::new_v4()).await.unwrap();
    let note = db
        .observe(input(), SourceAccess::Import, None)
        .await
        .unwrap();
    let index = Index::new(db.clone(), dir.path().join("unused"));
    let version = db
        .read(move |tx| Ok(store::get(tx, note.event)?.version))
        .await
        .unwrap();
    let busy = db.assess(&index, note.event, version, None).await.unwrap();
    assert_eq!(busy.decision, Decision::InsufficientEvidence);
    while index.flush().await.unwrap() {}
    let unrelated = db
        .assess(&index, note.event, version, Some("账号安全".into()))
        .await
        .unwrap();
    assert_eq!(unrelated.misses, 0);
    let answer = db.assess(&index, note.event, version, None).await.unwrap();
    assert_eq!(answer.form, Form::Original);
    assert_eq!(answer.decision, Decision::Keep);
    assert_eq!(answer.success, 1);
    let mut settings = db.settings().await.unwrap();
    settings.values.budget_ms = 0.try_into().unwrap();
    db.configure(settings.version, settings.values)
        .await
        .unwrap();
    let answer = db.assess(&index, note.event, version, None).await.unwrap();
    assert_eq!(answer.decision, Decision::InsufficientEvidence);
    assert_eq!(answer.success, 0);
    assert_eq!(answer.misses, 0);
    assert_eq!(db.sweep(&index, 0).await.unwrap(), 0);
}

#[tokio::test]
async fn multiple_devices_block_cleanup_and_single_device_can_release_only_the_failed_layer() {
    let dir = tempfile::tempdir().unwrap();
    let db = Store::open(dir.path(), Id::new_v4()).await.unwrap();
    let note = db
        .observe(input(), SourceAccess::Import, None)
        .await
        .unwrap();
    let device = db.device;
    db.write(move |tx| {
        let at = now();
        let event = store::get(tx, note.event)?;
        let original = original_id(note.event);
        let target = measure::Target::resolve(tx, event, at)?;
        let mut misses = vec![];
        for days in (0..3).rev() {
            let miss = sample(
                device,
                target.reference,
                300,
                at - days * DAY,
                Id::new_v4(),
                ProbeResult::Unreachable,
            );
            record(tx, original, &miss)?;
            misses.push(miss);
        }
        let latest = misses.last().unwrap();
        tx.exec(
            "UPDATE library SET devices=2,last_sync=$1 WHERE singleton=1",
            &[Value::Int(at)],
        )?;
        assert_eq!(
            decide(tx, &target, latest, true)?.decision,
            Decision::InsufficientEvidence
        );
        tx.exec(
            "UPDATE library SET devices=1,last_sync=$1 WHERE singleton=1",
            &[Value::Int(at - 300_000)],
        )?;
        assert_eq!(
            decide(tx, &target, latest, true)?.decision,
            Decision::InsufficientEvidence
        );
        tx.exec(
            "UPDATE library SET last_sync=$1,sync_error='offline' WHERE singleton=1",
            &[Value::Int(at)],
        )?;
        assert_eq!(
            decide(tx, &target, latest, true)?.decision,
            Decision::InsufficientEvidence
        );
        tx.exec("UPDATE library SET sync_error=NULL WHERE singleton=1", &[])?;
        let preview = decide(tx, &target, latest, false)?;
        assert!(!preview.released);
        assert_eq!(preview.decision, Decision::Release);
        assert!(decide(tx, &target, latest, true)?.released);
        assert!(store::fetch(tx, original)?.unwrap().fact.deleted());
        assert!(matches!(
            store::get(tx, episode_id(note.experience))?.fact,
            Fact::Episode(_)
        ));
        Ok(())
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn changing_the_budget_permanently_retires_previous_measurements() {
    let dir = tempfile::tempdir().unwrap();
    let db = Store::open(dir.path(), Id::new_v4()).await.unwrap();
    let note = db
        .observe(input(), SourceAccess::Import, None)
        .await
        .unwrap();
    let device = db.device;
    db.write(move |tx| {
        let at = now();
        let original = original_id(note.event);
        let event = store::get(tx, note.event)?;
        let target = measure::Target::resolve(tx, event, at)?;
        let mut previous = None;
        for days in [2, 1, 0, 0] {
            let miss = sample(
                device,
                target.reference,
                300,
                at - days * DAY,
                Id::new_v4(),
                ProbeResult::Unreachable,
            );
            record(tx, original, &miss)?;
            previous = Some(miss);
        }
        tx.exec(
            "UPDATE library SET devices=1,last_sync=$1 WHERE singleton=1",
            &[Value::Int(at)],
        )?;
        let latest = previous.unwrap();
        let report = decide(tx, &target, &latest, false)?;
        assert_eq!(report.misses, 3);
        assert_eq!(report.decision, Decision::Release);
        // A successful path must remain visible despite another same-day timeout.
        found(tx, device, target.reference, 300, at)?;
        record(tx, original, &latest)?;
        let report = decide(tx, &target, &latest, true)?;
        assert_eq!(report.decision, Decision::Keep);
        assert!(!report.released);
        Ok(())
    })
    .await
    .unwrap();
    for ceiling in [100, 300] {
        let mut prefs = db.settings().await.unwrap();
        prefs.values.budget_ms = ceiling.try_into().unwrap();
        db.configure(prefs.version, prefs.values).await.unwrap();
        db.read(move |tx| {
            assert_eq!(tx.count("SELECT count(*) AS n FROM capacity", &[])?, 0);
            assert!(matches!(
                store::get(tx, original_id(note.event))?.fact,
                Fact::Original(_)
            ));
            Ok(())
        })
        .await
        .unwrap();
    }
}

#[tokio::test]
async fn a_review_does_not_erase_or_train_on_failure_and_respects_paused_observation() {
    let dir = tempfile::tempdir().unwrap();
    let db = Store::open(dir.path(), Id::new_v4()).await.unwrap();
    let note = db
        .observe(input(), SourceAccess::Import, None)
        .await
        .unwrap();
    let version = db
        .read(move |tx| Ok(store::get(tx, note.event)?.version))
        .await
        .unwrap();
    let index = Index::new(db.clone(), dir.path().join("unused"));
    while index.flush().await.unwrap() {}
    let mut settings = db.settings().await.unwrap();
    settings.values.auto_release = true;
    let mut settings = db
        .configure(settings.version, settings.values)
        .await
        .unwrap();
    let unrelated = db
        .assess(&index, note.event, version, Some("红酒醒酒时间".into()))
        .await
        .unwrap();
    assert!(!unrelated.released);
    assert_eq!(unrelated.inconclusive, 1);
    settings.values.observe = false;
    db.configure(settings.version, settings.values)
        .await
        .unwrap();
    let check = db.assess(&index, note.event, version, None).await.unwrap();
    assert_eq!(check.decision, Decision::Keep);
    assert_eq!(check.success, 1);
    assert!(!check.released);
    assert!(matches!(
        db.probe(&index, note.event, version, Probe::Maintenance)
            .await,
        Err(Error::Denied)
    ));
    db.read(move |tx| {
        assert_eq!(tx.count("SELECT count(*) AS n FROM capacity", &[])?, 0);
        assert!(matches!(
            store::get(tx, original_id(note.event))?.fact,
            Fact::Original(_)
        ));
        Ok(())
    })
    .await
    .unwrap();
}
