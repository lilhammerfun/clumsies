//! Local declarations only. General extraction and inference belong to the
//! consent-gated worker. A sentence can discuss a different project from
//! either its neighbours or the checkout where it was written.
use super::{Catalog, recognize};
use clumsies_memory::{
    formation::{self, Suggestion},
    knowledge::{Meaning, Origin},
    text::{Quotations, contains_any, short},
    world::{Claim, Entity, NodeAttribute, Participant, ProjectScope, name_key},
};
use regex::Regex;
use std::sync::LazyLock;

static RELATION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"(?i)^((?:project\s+)?[\p{Han}[:alnum:]_+.#-]{1,48}?(?:\s*项目|\s+project|\s+repository|\s+repo)?)\s*",
        r"(的数据库是|的负责人是|决定使用|决定采用|决定重构|决定迁移|决定重写|决定|认为|不再使用|使用了|使用|采用了|采用|依赖于|依赖|",
        r"开发了|开发|还负责维护|负责维护|还维护|维护|就职于|任职于|负责|也叫|又叫|别名是|简称为|简称| uses | depends on | develops | maintains |",
        r" works for | is also known as |'s database is | no longer uses )\s*",
        r"([^，,。：:；;！？!?\n]{1,100})$",
    )).expect("declarative relation")
});

static LABEL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^([\p{Han}[:alnum:]_+.#-]{1,48})\s*(?:也是|是)\s*(?:一个|一种|一款)?\s*([\p{Han}[:alnum:]_+.#-]{1,32})$")
        .expect("object classification")
});

static ENVIRONMENT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^([\p{Han}[:alnum:]_+.#-]{1,48}?)\s*(?:只在|仅在|在)\s*([\p{Han}[:alnum:]_.-]{1,16}环境)(?:中|下)?\s*((?:使用|采用|依赖).+)$")
        .expect("qualified technology choice")
});

static MAINTAINER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"^([\p{Han}[:alnum:]_+.#-]{1,48}?)\s*由\s*([\p{Han}[:alnum:]_.-]{1,48}?)\s*(?:负责)?维护$",
    )
    .expect("passive maintenance relation")
});

// Keep dates at the precision supplied by the speaker. A month is
// not a timestamp and does not justify inventing a day or timezone.
static DATE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
    r"^((?:19|20)[0-9]{2}年(?:(?:1[0-2]|0?[1-9])月(?:(?:3[01]|[12][0-9]|0?[1-9])日)?)?)[，,\s]+(.+)$"
).expect("explicit date")
});

static LIST: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\s*、\s*|\s+(?:and|和|与|以及)\s+").expect("coordinated objects")
});

/// Preserve the commas inside instructions, dates and attributed speech.
/// Only split a list of complete, independent factual declarations.
fn declarations<'a>(catalog: &Catalog, sentence: &'a str, place: Option<&Entity>) -> Vec<&'a str> {
    if sentence.contains(['，', ',']) {
        let parts = sentence
            .split(['，', ','])
            .map(str::trim)
            .take(7)
            .collect::<Vec<_>>();
        if (2..=6).contains(&parts.len())
            && parts.iter().all(|s| {
                relation(catalog, s, place, &[]).is_some_and(|c| c.predicate != "assesses")
            })
        {
            return parts;
        }
    }
    vec![sentence]
}

/// Separate conjuncts only for additive statements with simple names.
/// Retain the complete utterance in the observation, never in each fact.
fn clauses(sentence: &str) -> Vec<String> {
    if let Some(c) = RELATION.captures(sentence)
        && matches!(
            c[2].trim().to_lowercase().as_str(),
            "使用"
                | "采用"
                | "依赖"
                | "依赖于"
                | "开发"
                | "开发了"
                | "维护"
                | "还负责维护"
                | "负责维护"
                | "还维护"
                | "不再使用"
                | "uses"
                | "depends on"
                | "develops"
                | "maintains"
        )
        && let Some(right) = c.get(3)
    {
        let parts = LIST.split(right.as_str()).collect::<Vec<_>>();
        if (2..=6).contains(&parts.len())
            && parts.iter().all(|p| {
                !p.is_empty()
                    && p.chars().count() <= 48
                    && p.chars()
                        .all(|c| c.is_alphanumeric() || "_+.#-".contains(c))
            })
        {
            return parts
                .into_iter()
                .map(|name| format!("{}{name}", &sentence[..right.start()]))
                .collect();
        }
    }
    vec![sentence.to_owned()]
}

pub(in crate::personal) fn project_label(text: &str) -> &str {
    let value = text
        .strip_suffix("项目")
        .unwrap_or(text)
        .trim()
        .trim_end_matches("这个")
        .trim();
    if let Some((a, b)) = value.split_once(' ') {
        if a.eq_ignore_ascii_case("project") {
            return b.trim();
        }
        if b.eq_ignore_ascii_case("project") {
            return a.trim();
        }
    }
    value
}

fn refers_to_an_object(name: &str) -> bool {
    matches!(
        name,
        "数据库" | "负责人" | "创始人" | "开发者" | "维护者" | "别名" | "简称"
    )
}

fn earlier_mentions<'a>(prior: &'a [Suggestion], name: &str) -> impl Iterator<Item = &'a Entity> {
    let key = name_key(name);
    prior
        .iter()
        .filter(|s| s.origin == Origin::Explicit)
        .filter_map(|s| s.meaning.claim.as_deref())
        .flat_map(Claim::entities)
        .filter(move |(role, e)| {
            matches!(*role, "subject" | "object")
                && e.kind != "alias"
                && e.names().any(|n| name_key(n) == key)
        })
        .map(|(_, e)| e)
}

/// A new alias can be used later in the same message. Copy the identity,
/// leaving the alias and its independent evidence on the original claim.
fn in_message(
    catalog: &Catalog,
    prior: &[Suggestion],
    spelling: &str,
    resolved: Entity,
) -> Option<Entity> {
    let mut mentions = earlier_mentions(prior, spelling);
    let Some(first) = mentions.next() else {
        return Some(resolved);
    };
    if mentions.any(|e| e.id() != first.id())
        || catalog.by_name.contains_key(&name_key(spelling)) && resolved.id() != first.id()
    {
        return None;
    }
    let mut entity = first.clone();
    entity.aliases.clear();
    Some(entity)
}

// Only a known, unambiguous subject can acquire a scalar attribute.
// A predicate with an object (e.g. database_is) keeps its existing edge.
fn annotation(catalog: &Catalog, sentence: &str, prior: &[Suggestion]) -> Option<Claim> {
    let label = LABEL.captures(sentence);
    let (subject, name, value) = if let Some((subject, tail)) = sentence.split_once('的') {
        let (name, value) = tail.split_once('是')?;
        (subject, name, value)
    } else {
        let c = label.as_ref()?;
        let value = c.get(2)?.as_str();
        if ![
            "框架",
            "库",
            "工具",
            "项目",
            "平台",
            "语言",
            "系统",
            "数据库",
            "公司",
            "团队",
            "组织",
            "技术",
            "应用",
            "协议",
            "服务",
            "组件",
            "工程师",
            "设计师",
            "设计工具",
        ]
        .iter()
        .any(|suffix| value.ends_with(suffix))
        {
            return None;
        }
        (c.get(1)?.as_str(), "标签", value)
    };
    let (name, value) = (name.trim(), value.trim());
    if name.is_empty()
        || value.is_empty()
        || name.chars().count() > 40
        || refers_to_an_object(name)
        || name.contains(['，', ',', '。', '：', ':', '；', ';', '\n'])
        || value.contains(['，', ',', '。', '；', ';', '\n', '？', '?'])
        || value.ends_with(['吗', '吧', '呢'])
        || value.starts_with(['否', '不'])
        || contains_any(
            value,
            &[
                "可能", "还是", "也许", "应该", "大概", "什么", "谁", "几号", "哪", "多少", "是否",
            ],
        )
        || contains_any(name, &["不", "应该", "可能", "究竟", "到底", "难道"])
    {
        return None;
    }
    let subject = subject.trim();
    let entity = if !catalog.by_name.contains_key(&name_key(subject)) && !catalog.overflow {
        // A preceding declaration in this same message may introduce the
        // name for the first time. Refuse an ambiguous or inferred subject.
        let mut matches = earlier_mentions(prior, subject);
        let mut entity = match matches.next() {
            Some(entity) => entity.clone(),
            None if name == "标签"
                && subject.starts_with(|c: char| c.is_ascii_uppercase())
                && !matches!(subject, "I" | "We" | "It" | "You") =>
            {
                catalog.resolve("entity", subject)?
            }
            None => return None,
        };
        if matches.any(|e| e.id() != entity.id()) {
            return None;
        }
        entity.aliases.clear();
        entity
    } else {
        let known = known_subject(catalog, subject)?;
        if earlier_mentions(prior, subject).any(|e| e.id() != known.id()) {
            return None;
        }
        known
    };
    let attribute = match name {
        "标签" | "类型" => NodeAttribute::Label {
            value: value.into(),
        },
        _ => NodeAttribute::Property {
            name: name.into(),
            value: value.into(),
        },
    };
    Some(Claim {
        predicate: attribute.predicate().into(),
        attribute: Some(attribute),
        participants: vec![Participant::new("subject", entity)],
        application: ProjectScope::default(),
    })
}

fn known_subject(catalog: &Catalog, name: &str) -> Option<Entity> {
    if catalog.overflow {
        return None;
    }
    let mut entries = catalog
        .by_name
        .get(&name_key(name))?
        .iter()
        .filter(|e| e.kind != "alias");
    let first = entries.next()?;
    if entries.next().is_some() {
        return None;
    }
    Some(first.clone())
}

fn relation(
    catalog: &Catalog,
    sentence: &str,
    place: Option<&Entity>,
    prior: &[Suggestion],
) -> Option<Claim> {
    if speculative(sentence)
        || ["负责维护", "维护", "开发", "负责"]
            .iter()
            .any(|v| sentence.starts_with(v) && sentence.contains('的'))
    {
        return None;
    }
    let sentence = sentence
        .strip_prefix("请记住")
        .or_else(|| sentence.strip_prefix("记住"))
        .unwrap_or(sentence)
        .trim_start_matches(['，', ',', '：', ':', ' ']);
    let date = DATE.captures(sentence);
    let sentence = date.as_ref().map_or(sentence, |d| &d[2]);
    if let Some(claim) = annotation(catalog, sentence, prior) {
        return Some(claim);
    }
    let captured = RELATION.captures(sentence)?;
    let left = captured[1].trim();
    let verb = captured[2].trim().to_lowercase();
    let right = captured[3].trim();
    if [
        "请",
        "帮我",
        "以后",
        "今后",
        "如果",
        "假如",
        "不要",
        "能否",
        "如何",
        "怎么",
        "我们应该",
        "你",
    ]
    .iter()
    .any(|p| left.starts_with(p))
        || matches!(
            left,
            "今天" | "这次" | "可以" | "应该" | "不" | "一直" | "需要" | "请问" | "是否"
        )
        || left.ends_with([
            '不', '想', '要', '请', '能', '会', '否', '未', '在', '让', '该', '将', '用', '也',
            '才', '再', '去',
        ])
        || [
            "没有", "尚未", "计划", "考虑", "打算", "准备", "建议", "可能", "希望",
        ]
        .iter()
        .any(|p| left.ends_with(p))
        || !identifiable(right)
        || right.ends_with(['吗', '呢', '吧'])
    {
        return None;
    }
    let (predicate, subject_kind, object_kind) = match verb.as_str() {
        "开发" | "开发了" | "develops" => ("develops", "person", "project"),
        "维护" | "还负责维护" | "负责维护" | "还维护" | "maintains" => {
            ("maintains", "person", "project")
        }
        "负责" => ("responsible_for", "person", "project"),
        "任职于" | "就职于" | "works for" => ("works_for", "person", "organization"),
        "的负责人是" => ("led_by", "project", "person"),
        "的数据库是" | "'s database is" => ("database_is", "project", "technology"),
        "决定重构" | "决定重写" | "决定迁移" => ("decided", "person", "project"),
        "认为" => ("assesses", "person", "assessment"),
        "决定" | "决定采用" | "决定使用" => ("decided", "project", "decision"),
        "依赖" | "依赖于" | "depends on" => ("depends_on", "project", "technology"),
        "不再使用" | "no longer uses" => ("stopped_using", "project", "technology"),
        "又叫" | "也叫" | "别名是" | "简称" | "简称为" | "is also known as" => {
            ("also_known_as", "project", "alias")
        }
        _ => ("uses", "project", "technology"),
    };
    let distinct = left
        .strip_prefix("另一位")
        .or_else(|| left.strip_prefix("另一个"));
    let subject_name = project_label(distinct.unwrap_or(left).trim());
    if contains_any(left, &["只在", "仅在", "只有", "仅限"]) {
        return None;
    }
    let mut subject = if distinct.is_some() {
        if subject_kind != "person"
            || !identifiable(subject_name)
            || catalog.overflow
            || !catalog
                .candidates("person", subject_name)
                .iter()
                .any(|e| e.name != "本人")
                && !earlier_mentions(prior, subject_name)
                    .any(|e| e.kind == "person" && e.name != "本人")
        {
            return None;
        }
        let occurrence = clumsies_memory::stable_id(
            "distinct-mention",
            &[&catalog.source?.to_string(), &prior.len().to_string()],
        );
        Entity::introduced("person", subject_name, occurrence)
    } else if recognize::here(left).is_some_and(|cue| left.eq_ignore_ascii_case(cue)) {
        let project = place?;
        if project.identity.is_some() {
            project.clone()
        } else {
            catalog.resolve("project", &project.name)?
        }
    } else if matches!(left, "我" | "本人" | "I") {
        Entity::named("person", "本人")
    } else {
        if matches!(
            left,
            "我们"
                | "该"
                | "它"
                | "他"
                | "她"
                | "他们"
                | "大家"
                | "用户"
                | "默认"
                | "系统"
                | "现在"
        ) {
            return None;
        }
        let kind = if subject_kind == "person"
            && (left.ends_with("项目")
                || (!catalog.candidates("project", subject_name).is_empty()
                    && catalog.candidates("person", subject_name).is_empty()))
        {
            "project"
        } else {
            subject_kind
        };
        if predicate == "also_known_as" && catalog.by_name.contains_key(&name_key(subject_name)) {
            known_subject(catalog, subject_name)?
        } else {
            let resolved =
                catalog.resolve_endpoint(kind, subject_name, Some(project_label(right)))?;
            in_message(catalog, prior, subject_name, resolved)?
        }
    };
    let value = match object_kind {
        "decision" => right,
        "project" => project_label(right),
        "technology" => [
            " 用于", " 作为", " 存储", " 进行", " 实现", " 来", " to ", " for ",
        ]
        .iter()
        .filter_map(|m| right.split_once(m).map(|(head, _)| head))
        .min_by_key(|s| s.len())
        .unwrap_or(right)
        .trim(),
        _ => right,
    };
    let object = catalog.resolve_endpoint(object_kind, value, Some(subject_name))?;
    let object = if object_kind == "alias" {
        object
    } else {
        in_message(catalog, prior, value, object)?
    };
    if predicate == "also_known_as" {
        if name_key(&subject.name) == name_key(&object.name) {
            return None;
        }
        subject.aliases.push(object.name.clone());
    }
    let project = if subject.kind == "project" {
        Some(subject.clone())
    } else if object.kind == "project" {
        Some(object.clone())
    } else {
        None
    };
    let application = project.map_or_else(
        || ProjectScope::Unspecified {
            observed_in: place.cloned(),
        },
        |p| ProjectScope::Projects { projects: vec![p] },
    );
    let mut participants = vec![Participant::new("subject", subject)];
    if predicate != "also_known_as" {
        participants.push(Participant::new("object", object));
    }
    if predicate == "decided" && object_kind == "project" {
        participants.push(Participant::new(
            "action",
            Entity::named("activity", verb.trim_start_matches("决定")),
        ));
    }
    if matches!(predicate, "decided" | "assesses")
        && let Some(when) = &date
    {
        participants.push(Participant::new("time", Entity::named("date", &when[1])));
    }
    if object_kind == "technology"
        && let Some(technology) = right.strip_prefix(value).filter(|s| !s.trim().is_empty())
    {
        participants.push(Participant::new(
            "purpose",
            Entity::named("activity", technology.trim()),
        ));
    }
    Some(Claim {
        attribute: None,
        predicate: predicate.into(),
        participants,
        application,
    })
}

fn declarative(sentence: &str, claim: Claim) -> Suggestion {
    let topic = match claim.predicate.as_str() {
        "decided" => "项目决策",
        "assesses" => "观点与评价",
        "uses" | "stopped_using" | "depends_on" | "database_is" => "技术关系",
        "also_known_as" => "实体别名",
        "has_property" | "has_label" => "节点属性",
        _ => "事实与关系",
    };
    let meaning = Meaning {
        title: short(sentence, 40),
        topic: topic.into(),
        statement: sentence.into(),
        scope: "相关实体".into(),
        only_here: false,
        conditions: vec![],
        exceptions: vec![],
        guidance: sentence.into(),
        rationale: String::new(),
        claim: Some(Box::new(claim)),
    };
    Suggestion {
        meaning,
        origin: Origin::Explicit,
    }
}

fn instruction(catalog: &Catalog, sentence: &str, place: Option<&Entity>) -> Option<Suggestion> {
    let application = catalog.application(sentence, place, true);
    let project_names: Vec<_> = catalog
        .matches(sentence)
        .into_iter()
        .filter(|s| !catalog.candidates("project", s).is_empty())
        .collect();
    let text = recognize::directive(sentence, &application, &project_names);
    let mut suggestion = formation::from_user(&text).into_iter().next()?;
    let meaning = &mut suggestion.meaning;
    let mut participants = vec![Participant::new("subject", Entity::named("person", "本人"))];
    if meaning.scope != "通用" {
        participants.push(Participant::new(
            "activity",
            Entity::named("activity", &meaning.scope),
        ));
    }
    if meaning.scope == "比较方案" {
        participants.push(Participant::new(
            "object",
            Entity::named("format", "对比表"),
        ));
    }
    for e in catalog.mentions(&text) {
        if !matches!(e.kind.as_str(), "project" | "format" | "activity" | "alias")
            && e.name != "本人"
        {
            participants.push(Participant::new("object", e));
        }
        if participants.len() == 12 {
            break;
        }
    }
    meaning.claim = Some(Box::new(Claim {
        attribute: None,
        predicate: "requests".into(),
        participants,
        application,
    }));
    Some(suggestion)
}

fn identifiable(value: &str) -> bool {
    ![
        "一个", "一种", "一些", "某个", "某种", "一款", "这个", "那个", "什么", "哪种", "哪个",
        "谁", "其他", "another ", "some ",
    ]
    .iter()
    .any(|p| value.starts_with(p))
        && !matches!(
            value,
            "他" | "她"
                | "它"
                | "他们"
                | "它们"
                | "某人"
                | "大家"
                | "框架"
                | "技术"
                | "工具"
                | "项目"
                | "系统"
                | "数据库"
        )
}

fn speculative(sentence: &str) -> bool {
    contains_any(
        &sentence.to_lowercase(),
        &[
            "建议",
            "打算使用",
            "可能使用",
            "或许",
            "是不是",
            "会不会",
            "考虑使用",
            "i suggest ",
            "i recommend ",
            "might use ",
            "could use ",
        ],
    )
}

static ENGLISH_END: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\.\s+").expect("English sentence boundary"));

fn statements(text: &str) -> impl Iterator<Item = &str> {
    let mut quotes = Quotations::default();
    ENGLISH_END
        .split(text)
        .flat_map(|part| part.split_inclusive(['。', '！', '？', '?', '!', '\n', '；', ';']))
        .take(32)
        .filter(move |sentence| {
            // A quote may span several sentences. Neither the middle of a
            // quotation nor its final clause is a new speaker assertion.
            matches!(quotes.outside(sentence), std::borrow::Cow::Borrowed(_))
        })
        .map(str::trim)
        .filter(|s| {
            !s.ends_with(['?', '？'])
                && !s.starts_with(['>', '“', '"', '「', '‘'])
                && !contains_any(
                    &s.to_lowercase(),
                    &[
                        "假如",
                        "假设",
                        "假使",
                        "据说",
                        "计划使用",
                        "没有使用",
                        "考虑采用",
                        "比如",
                        "示例",
                        "例如",
                        "他说",
                        "她说",
                        "有人说",
                        "如果",
                        "并非所有项目",
                        "不是所有项目",
                        "除外",
                        "imagine ",
                        "suppose ",
                        "for example",
                        "what if ",
                        "not all projects",
                        "except ",
                    ],
                )
        })
        .map(|s| s.trim_end_matches(['。', '！', '!', '；', ';', '.']))
        .filter(|s| (3..=512).contains(&s.chars().count()))
}

pub(in crate::personal) fn environment(sentence: &str) -> Option<&str> {
    Some(ENVIRONMENT.captures(sentence)?.get(2)?.as_str())
}

pub(in crate::personal) fn supports_attribute(sentence: &str, attribute: &NodeAttribute) -> bool {
    let value = match attribute {
        NodeAttribute::Label { value } => value,
        NodeAttribute::Property { name, value } => {
            if refers_to_an_object(name)
                || matches!(name.as_str(), "标签" | "类型")
                || !super::contains_name(sentence, name)
            {
                return false;
            }
            value
        }
    };
    super::contains_name(sentence, value) && environment(sentence).is_none()
}

/// Two separate sentences or two differently qualified mentions cannot
/// establish which assertion a proposal is citing.
pub(in crate::personal) fn assertion<'a>(text: &'a str, labels: &[&str]) -> Option<&'a str> {
    if text.len() > 16_384
        || text.contains("\u{0060}\u{0060}\u{0060}")
        || labels.is_empty()
        || formation::withdrawal(text).is_some()
        || labels.iter().any(|s| !identifiable(s))
    {
        return None;
    }
    let mut matches = statements(text)
        .filter(|s| !s.ends_with(['吗', '呢', '吧']) && !speculative(s))
        .filter(|s| {
            !contains_any(
                &s.to_lowercase(),
                &[
                    "不使用",
                    "未使用",
                    "不采用",
                    "未采用",
                    "并非",
                    "并不",
                    "从未",
                    "并没有",
                    "does not ",
                    "doesn't ",
                    "never ",
                    "is not ",
                    "isn't ",
                ],
            )
        })
        .filter(|s| {
            !s.contains(['，', ','])
                || s.split(['，', ','])
                    .all(|part| RELATION.is_match(part.trim()))
        })
        .flat_map(|s| s.split(['，', ',']).map(str::trim))
        .filter(|s| {
            !s.is_empty()
                && labels.iter().all(|name| super::contains_name(s, name))
                && (!s.contains("只在") && !s.contains("仅在") || environment(s).is_some())
        });
    let matched = matches.next()?;
    matches.next().is_none().then_some(matched)
}

pub(super) fn extract(catalog: &Catalog, text: &str, place: Option<&Entity>) -> Vec<Suggestion> {
    if text.len() > 16_384
        || text.contains("\u{0060}\u{0060}\u{0060}")
        || formation::withdrawal(text).is_some()
    {
        return vec![];
    }
    let mut out = Vec::new();
    for sentence in statements(text)
        .flat_map(|s| declarations(catalog, s, place))
        .flat_map(clauses)
    {
        let environment = ENVIRONMENT.captures(&sentence);
        let canonical = if let Some(c) = &environment {
            format!("{} {}", &c[1], &c[3])
        } else if let Some(c) = MAINTAINER.captures(&sentence) {
            format!("{}维护 {}", &c[2], &c[1])
        } else {
            sentence.clone()
        };
        let suggestion = relation(catalog, &canonical, place, &out)
            .map(|claim| {
                let mut suggestion = declarative(&sentence, claim);
                if let Some(c) = environment {
                    suggestion.meaning.conditions.push(vec![c[2].to_owned()]);
                }
                suggestion
            })
            .or_else(|| instruction(catalog, &sentence, place));
        if let Some(s) = suggestion
            && s.meaning.validate().is_ok()
        {
            out.push(s);
        }
        if out.len() == 6 {
            break;
        }
    }
    out
}
