//! A learned rule must survive review, a counterexample and changes in
//! source availability without gaining authority from the agent's own words.
use super::*;
use clumsies_bridge::api::Proposal;
use clumsies_memory::{
    RuleError,
    knowledge::{Change, Knowledge, Meaning, Origin, Relation, Validity},
    record::Fact,
};

fn principle(sources: Vec<Id>) -> Proposal {
    Proposal {
        sources,
        principle: true,
        relation: Relation::Supports,
        qualification: None,
        existing: None,
        version: None,
        meaning: Meaning {
            claim: None,
            title: "升级前核对接口".into(),
            topic: "接口兼容性".into(),
            scope: "评估升级".into(),
            statement: "升级服务前先核对接口兼容性".into(),
            guidance: "先列出不兼容的接口变动".into(),
            rationale: "两次服务升级都因为接口变化需要回退".into(),
            conditions: vec![vec!["升级".into()]],
            exceptions: vec!["全新安装".into()],
            only_here: false,
        },
    }
}

async fn rule(l: &Library, id: Id) -> Knowledge {
    let Fact::Knowledge(k) = l.document(id).await.fact else {
        panic!()
    };
    k
}

async fn applies(l: &Library, id: Id, goal: &str) -> bool {
    let outcome = world::find(l, world::question(None, goal)).await;
    assert_ne!(
        outcome.record.reason,
        clumsies_memory::recall::StopReason::Deadline
    );
    outcome.hits.iter().any(|hit| hit.reference.id == id)
}

#[tokio::test]
async fn only_independent_observations_support_a_principle_and_the_owner_can_narrow_it() {
    let l = Library::open().await;
    let a = l
        .event("a", "1", Actor::User, "升级之后接口变化，只能回退。")
        .await;
    let echo = l
        .event("other", "1", Actor::Assistant, "升级服务需要考虑接口。")
        .await;
    assert!(matches!(
        l.db.learn("test", principle(vec![a.event, echo.event]))
            .await,
        Err(Error::Denied)
    ));
    let mut same = input("a", "2", Actor::User, "这次升级已回退。");
    same.experience = Some(a.experience);
    let same = l.db.observe(same, SourceAccess::Host, None).await.unwrap();
    assert!(matches!(
        l.db.learn("test", principle(vec![a.event, same.event]))
            .await,
        Err(Error::Rule(RuleError::Invalid(_)))
    ));
    let b = l
        .event("b", "1", Actor::Result, "第二次升级因接口不兼容已回退。")
        .await;
    let id =
        l.db.learn("test", principle(vec![a.event, b.event]))
            .await
            .unwrap();
    let active = rule(&l, id).await;
    assert_eq!(active.current().origin, Origin::Principle);
    assert_eq!(active.support_count(), 2);
    assert!(applies(&l, id, "评估生产环境升级服务的接口兼容性").await);
    assert!(!applies(&l, id, "全新安装或升级时的接口兼容性").await);

    let exception = l
        .event(
            "c",
            "1",
            Actor::User,
            "沙盒每天清空，不用为升级检查兼容性。",
        )
        .await;
    let mut counter = principle(vec![exception.event]);
    counter.existing = Some(id);
    counter.version = Some(l.document(id).await.version);
    counter.relation = Relation::Contradicts;
    l.db.learn("test", counter).await.unwrap();
    let suspended = rule(&l, id).await;
    assert_eq!(suspended.current().validity, Validity::NeedsClarification);
    assert!(!applies(&l, id, "评估沙盒升级服务的接口兼容性").await);

    let mut meaning = suspended.current().meaning.clone();
    meaning.conditions.push(vec!["生产环境".into()]);
    meaning.exceptions.push("沙盒".into());
    meaning.scope = "生产环境升级".into();
    l.db.change(
        id,
        l.document(id).await.version,
        Change::Correct {
            meaning: Box::new(meaning),
        },
    )
    .await
    .unwrap();
    let corrected = rule(&l, id).await;
    assert_eq!(corrected.current().origin, Origin::Corrected);
    assert_eq!(corrected.support_count(), 0);
    assert!(corrected.history().iter().any(|r| {
        r.evidence
            .iter()
            .any(|e| e.observation == exception.event && e.relation == Relation::Contradicts)
    }));
    assert!(applies(&l, id, "评估生产环境升级服务的接口兼容性").await);
    assert!(!applies(&l, id, "评估沙盒升级服务的接口兼容性").await);
}

#[tokio::test]
async fn old_support_follows_event_time_in_either_order_and_disappears_with_its_source() {
    use clumsies_bridge::{api::SourceRequest, library::Availability};
    use clumsies_memory::experience::episode_id;

    let day = 86_400_000;
    let today = crate::personal::now();
    let first = today - 400 * day;
    let second = first + 2 * day;
    let mut forward = None;
    for order in [[first, second], [second, first]] {
        let l = Library::open().await;
        let mut before = None;
        let mut after = None;
        for time in order {
            let mut input = input(&time.to_string(), "1", Actor::User, "林然维护 Atlas。");
            input.occurred_at = Some(time);
            let item =
                l.db.observe(input.clone(), SourceAccess::Import, None)
                    .await
                    .unwrap();
            assert_eq!(item.affected.len(), 1);
            assert!(
                l.db.observe(input, SourceAccess::Import, None)
                    .await
                    .unwrap()
                    .duplicate
            );
            if time == first {
                before = Some(item);
            } else {
                after = Some(item);
            }
        }
        let (a, b) = (before.unwrap(), after.unwrap());
        let id = a.affected[0];
        assert_eq!(b.affected, [id]);
        let knowledge = rule(&l, id).await;
        let strength = knowledge.retention();
        assert_eq!(knowledge.support_count(), 2);
        assert_eq!(strength.reinforced_at, second);
        assert!(strength.remaining(today) < 0.001);
        assert_eq!(*forward.get_or_insert(strength), strength);
        assert!(applies(&l, id, "谁维护 Atlas？").await);
        assert_eq!(rule(&l, id).await.retention(), strength);
        let root = l.document(b.experience).await;
        l.db.delete(root.id, root.version).await.unwrap();
        let single = rule(&l, id).await;
        assert_eq!(single.support_count(), 1);
        assert_eq!(single.retention().reinforced_at, first);
        assert!(single.retention().half_life_days < strength.half_life_days);
        let root = l.document(a.experience).await;
        assert_eq!(
            l.db.release_originals(root.id, root.version).await.unwrap(),
            1
        );
        assert!(!l.document(episode_id(root.id)).await.fact.deleted());
        assert_eq!(rule(&l, id).await.retention(), single.retention());
        assert!(applies(&l, id, "谁维护 Atlas？").await);
        let page =
            l.db.source(SourceRequest {
                event: a.event,
                version: None,
                offset: 0,
            })
            .await
            .unwrap();
        assert_eq!(page.availability, Availability::Discarded);
        assert_eq!(page.text, None);
    }
}
