use super::*;
use clumsies_memory::{
    formation,
    knowledge::{Evidence, Knowledge, Relation},
    record::{Document, Fact},
};
use sha2::{Digest, Sha256};

fn legacy_knowledge(graph: bool) -> Result<Document> {
    use clumsies_memory::{
        knowledge::Change,
        world::{Claim, Entity, Participant, ProjectScope},
    };
    let mut suggestion = formation::from_user("以后比较方案先给我表格").remove(0);
    if graph {
        suggestion.meaning.claim = Some(Box::new(Claim {
            attribute: None,
            predicate: "requests".into(),
            participants: vec![Participant::new("subject", Entity::named("person", "本人"))],
            application: ProjectScope::Projects {
                projects: vec![Entity::project("星河")],
            },
        }));
    }
    let mut k = Knowledge::propose(
        suggestion.meaning,
        suggestion.origin,
        Evidence {
            mentions: vec![],
            recorded_at: None,
            experience: Id::new_v4(),
            observation: Id::new_v4(),
            relation: Relation::Supports,
            qualification: None,
        },
        10,
        Default::default(),
    )?;
    let id = k.current().meaning.key();
    if graph {
        let mut meaning = Box::new(k.current().meaning.clone());
        meaning.claim.as_mut().unwrap().application = ProjectScope::Projects {
            projects: vec![Entity::project("晨光")],
        };
        k.change(k.current().id, Change::Correct { meaning }, 20)?;
    }
    Ok(Document::new(id, Fact::Knowledge(k), 20))
}

fn legacy_bytes(doc: &Document, graph: bool) -> Result<Vec<u8>> {
    if graph {
        return Ok(serde_json::to_vec(doc)?);
    }
    fn remove_time(v: &mut serde_json::Value) {
        if let Some(map) = v.as_object_mut() {
            map.remove("period");
            for v in map.values_mut() {
                remove_time(v);
            }
        }
    }
    let mut old = serde_json::to_value(doc)?;
    remove_time(&mut old);
    Ok(serde_json::to_vec(&old)?)
}

fn old_library(path: &Path, owner: Id, graph: bool) -> Result<(Document, Id, Settings)> {
    let (mut db, empty) = admit(path)?;
    assert!(empty);
    install_base(&mut db, owner)?;
    let mut tx = db.begin_transaction()?;
    let row = tx
        .one("SELECT device,settings FROM library WHERE singleton=1", &[])?
        .unwrap();
    if graph {
        super::super::entities::install(&mut tx)?;
        tx.exec("UPDATE library SET schema_version=5 WHERE singleton=1", &[])?;
    }
    let doc = legacy_knowledge(graph)?;
    let bytes = legacy_bytes(&doc, graph)?;
    let digest = Sha256::digest(&bytes);
    tx.exec("INSERT INTO records(id,kind,version,dirty,changed,seq,deleted,status,explicit_rule,
        only_here,title,topic,searchable,content,compressed,digest)
        VALUES($1,'knowledge',$2,false,20,1,false,'active',true,false,'比较','偏好','比较',$3,false,$4)",
        &[key(doc.id),key(doc.version),Value::Binary(bytes),Value::Binary(digest.to_vec())])?;
    tx.commit()?;
    Ok((
        doc,
        row.id("device")?,
        serde_json::from_slice::<Settings>(row.bytes("settings")?)?,
    ))
}

#[tokio::test]
async fn upgrade_preserves_v4_bytes_settings_device_and_unknown_scope() {
    codec::install().unwrap();
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("personal.hawdb");
    let owner = Id::new_v4();
    let (original, device, settings) = blocking(move || old_library(&path, owner, false))
        .await
        .unwrap();
    let db = Store::open(directory.path(), owner).await.unwrap();
    assert_eq!(db.device, device);
    assert_eq!(db.settings().await.unwrap(), settings);
    db.read(move |tx| {
        let doc = super::super::get(tx, original.id)?;
        assert_eq!(doc.version, original.version);
        let Fact::Knowledge(k) = doc.fact else {
            panic!()
        };
        assert!(k.current().meaning.claim.is_none());
        assert!(k.current().period.is_none());
        assert_eq!(k.current().time().valid_at, 10);
        assert_eq!(tx.count("SELECT count(*) AS n FROM entity_names", &[])?, 0);
        assert_eq!(
            tx.count("SELECT count(*) AS n FROM records WHERE dirty=true", &[])?,
            0
        );
        let legacy = tx.count(
            "SELECT count(*) AS n FROM records WHERE application='unbound' AND descriptive=false",
            &[],
        )?;
        assert_eq!(legacy, 1);
        Ok(())
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn upgrade_indexes_v5_revision_keys_without_reissuing_the_fact() {
    use super::super::timeline;
    use clumsies_memory::world::Entity;
    codec::install().unwrap();
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("personal.hawdb");
    let owner = Id::new_v4();
    let (original, _, _) = blocking(move || old_library(&path, owner, true))
        .await
        .unwrap();
    let db = Store::open(directory.path(), owner).await.unwrap();
    db.read(move |tx| {
        let doc = super::super::get(tx, original.id)?;
        assert_eq!(doc.version, original.version);
        let Fact::Knowledge(k) = doc.fact else {
            panic!()
        };
        assert_eq!(timeline::related(tx, &k.current().meaning)?, [original.id]);
        assert_eq!(
            timeline::related(tx, &k.history()[0].meaning)?,
            [original.id]
        );
        assert_eq!(
            timeline::former(tx, Entity::project("星河").id())?,
            [original.id]
        );
        assert_eq!(
            tx.count("SELECT count(*) AS n FROM records WHERE dirty=true", &[])?,
            0
        );
        Ok(())
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn v7_upgrade_indexes_support_without_counting_an_unsynced_observation() {
    codec::install().unwrap();
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("personal.hawdb");
    let owner = Id::new_v4();
    let doc = blocking(move || {
        // This library reached v7 before its observation arrived.
        let (doc, _, _) = old_library(&path, owner, false)?;
        let (mut db, _) = admit(&path)?;
        let mut tx = db.begin_transaction()?;
        super::super::entities::install(&mut tx)?;
        super::super::timeline::install(&mut tx)?;
        install_scope(&mut tx)?;
        backfill(&mut tx, 5)?;
        tx.exec("UPDATE library SET schema_version=7 WHERE singleton=1", &[])?;
        tx.commit()?;
        Ok(doc)
    })
    .await
    .unwrap();
    let db = Store::open(directory.path(), owner).await.unwrap();
    let detail = db.detail(doc.id, 0).await.unwrap();
    assert_eq!(detail.document.version, doc.version);
    assert_eq!(detail.state.unwrap().observations, 0);
    db.read(move |tx| {
        assert_eq!(
            tx.count(
                "SELECT count(*) AS n FROM memory_events WHERE source_id=$1",
                &[key(doc.id)]
            )?,
            1
        );
        assert_eq!(
            tx.count("SELECT count(*) AS n FROM records WHERE dirty=true", &[])?,
            0
        );
        Ok(())
    })
    .await
    .unwrap();
}

fn v6_library(path: &Path, owner: Id, with_columns: bool) -> Result<Document> {
    let (doc, _, _) = old_library(path, owner, true)?;
    let (mut db, _) = admit(path)?;
    let mut tx = db.begin_transaction()?;
    super::super::timeline::install(&mut tx)?;
    super::super::timeline::replace(&mut tx, &doc)?;
    if with_columns {
        install_scope(&mut tx)?;
    }
    tx.exec("UPDATE library SET schema_version=6 WHERE singleton=1", &[])?;
    tx.commit()?;
    Ok(doc)
}

#[tokio::test]
async fn upgrade_opens_details_for_both_v6_layouts_without_revision_or_resync() {
    codec::install().unwrap();
    for with_columns in [false, true] {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("personal.hawdb");
        let owner = Id::new_v4();
        let doc = blocking(move || v6_library(&path, owner, with_columns))
            .await
            .unwrap();
        for _ in 0..2 {
            let db = Store::open(directory.path(), owner).await.unwrap();
            let detail = db.detail(doc.id, 0).await.unwrap();
            assert_eq!(detail.document.version, doc.version);
            let original = serde_json::to_vec(&doc).unwrap();
            db.read(move |tx| {
                let row = tx.one(
                    "SELECT content,dirty,descriptive,application FROM records WHERE kind='knowledge'",
                    &[],
                )?.unwrap();
                assert_eq!(row.text("application")?, "projects");
                assert!(!row.flag("descriptive")?);
                assert!(!row.flag("dirty")?);
                assert_eq!(row.bytes("content")?, original);
                assert_eq!(tx.count("SELECT count(*) AS n FROM library WHERE schema_version=8", &[])?, 1);
                Ok(())
            }).await.unwrap();
        }
    }
}

#[tokio::test]
async fn corrupt_knowledge_rolls_back_the_entire_v6_upgrade() {
    codec::install().unwrap();
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("personal.hawdb");
    let owner = Id::new_v4();
    blocking(move || {
        let doc = v6_library(&path, owner, false)?;
        let (mut db, _) = admit(&path)?;
        let mut tx = db.begin_transaction()?;
        tx.exec(
            "UPDATE records SET digest=$1 WHERE id=$2",
            &[Value::Binary(vec![0; 32]), key(doc.id)],
        )?;
        tx.commit()?;
        Ok(())
    })
    .await
    .unwrap();
    assert!(matches!(
        Store::open(directory.path(), owner).await,
        Err(Error::Integrity)
    ));
    let path = directory.path().join("personal.hawdb");
    blocking(move || {
        let (mut db, _) = admit(&path)?;
        let mut tx = db.begin_transaction()?;
        assert_eq!(
            tx.count(
                "SELECT count(*) AS n FROM library WHERE schema_version=6",
                &[]
            )?,
            1
        );
        let columns = tx.rows(
            "SELECT column_name FROM information_schema.columns WHERE table_name='records'",
            &[],
        )?;
        for row in columns {
            assert!(!matches!(
                row.text("column_name")?,
                "application" | "descriptive"
            ));
        }
        Ok(())
    })
    .await
    .unwrap();
}
