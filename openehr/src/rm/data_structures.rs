//! The openEHR **Data Structures Information Model**: how leaf values are
//! arranged into trees, tables, lists, and time series.
//!
//! ```text
//! DATA_STRUCTURE                  ITEM              EVENT<T>
//! └── ITEM_STRUCTURE              ├── CLUSTER       ├── POINT_EVENT<T>
//!     ├── ITEM_SINGLE             └── ELEMENT       └── INTERVAL_EVENT<T>
//!     ├── ITEM_LIST
//!     ├── ITEM_TABLE          HISTORY<T>
//!     └── ITEM_TREE
//! ```
//!
//! # The four ways to say nothing
//!
//! [`Element`] is where openEHR's most under-appreciated design decision lives.
//! An element either has a `value` **or** a `null_flavour`, never both and
//! never neither, and the null flavour distinguishes four situations that a
//! database `NULL` flattens into one:
//!
//! | Flavour | Means |
//! | --- | --- |
//! | `271｜no information｜` | nobody looked |
//! | `253｜unknown｜` | somebody looked and could not find out |
//! | `272｜masked｜` | the value exists and is withheld |
//! | `273｜not applicable｜` | the question does not arise |
//!
//! "No allergy history recorded" and "no known allergies" are the first and
//! the fourth, and prescribing software that treats them alike will eventually
//! give a penicillin-allergic patient penicillin. This module makes the
//! distinction impossible to drop: [`Element::new_null`] requires a flavour,
//! and [`Element::new`] refuses one.
//!
//! # `INTERVAL_EVENT` is not a `POINT_EVENT` with extra fields
//!
//! An interval event's `time` is the **end** of the interval it summarises, and
//! `math_function` says what the summary is: a maximum, a mean, a total. A
//! reader that treats `time` as an instant places an eight-hour urine output at
//! the moment the bag was measured. [`IntervalEvent::interval_start_time`]
//! exists so the other end is derivable rather than assumed.

use crate::base::iso8601;
use crate::error::ParseError;
use crate::rm::common::{LocatableAttrs, impl_locatable};
use crate::rm::data_types::{DataValue, DvCodedText, DvDateTime, DvDuration, Text};
use crate::rm::rm_type_tag;
use crate::terminology;
use serde::{Deserialize, Serialize};

rm_type_tag!(HistoryTag, "HISTORY");

/// A leaf node holding one data value, or a reason there is none.
///
/// ```
/// use openehr::rm::common::LocatableAttrs;
/// use openehr::rm::data_structures::Element;
/// use openehr::rm::data_types::{DataValue, DvQuantity};
/// use openehr::terminology::null_flavour;
///
/// let systolic = Element::new(
///     LocatableAttrs::named("Systolic", "at0004").unwrap(),
///     DataValue::Quantity(DvQuantity::new(184.0, "mm[Hg]").unwrap()),
/// );
/// assert!(!systolic.is_null());
///
/// let withheld = Element::new_null(
///     LocatableAttrs::named("HIV status", "at0011").unwrap(),
///     null_flavour::MASKED,
/// ).unwrap();
/// assert!(withheld.is_null());
/// assert_eq!(withheld.null_flavour().unwrap().value(), "masked");
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Element {
    #[serde(flatten)]
    locatable: LocatableAttrs,
    // Boxed for deserializer frame size; see the note on
    // `LocatableAttrs::archetype_details` and spec/audit.md A-03.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    value: Option<Box<DataValue>>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    null_flavour: Option<DvCodedText>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    null_reason: Option<Text>,
}

impl_locatable!(Element, "ELEMENT");

impl Element {
    /// Builds an element with a value.
    #[must_use]
    pub fn new(locatable: LocatableAttrs, value: DataValue) -> Self {
        Self {
            locatable,
            value: Some(Box::new(value)),
            null_flavour: None,
            null_reason: None,
        }
    }

    /// Builds an element with no value and a reason there is none.
    ///
    /// # Errors
    ///
    /// Returns [`ParseError`] if the code is not in the `null_flavours` group.
    /// Taking a code rather than a `DV_CODED_TEXT` makes it impossible to
    /// invent a fifth null flavour, which is what happens the moment the type
    /// permits free text here.
    ///
    /// # Examples
    ///
    /// ```
    /// use openehr::rm::common::LocatableAttrs;
    /// use openehr::rm::data_structures::Element;
    /// use openehr::terminology::null_flavour;
    ///
    /// let smoking = LocatableAttrs::named("Smoking status", "at0002")?;
    /// let withheld = Element::new_null(smoking.clone(), null_flavour::MASKED)?;
    /// assert!(withheld.value().is_none());
    /// assert_eq!(withheld.null_flavour().map(|c| c.value()), Some("masked"));
    /// // There are four null flavours, and a fifth cannot be invented.
    /// assert!(Element::new_null(smoking, "999").is_err());
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn new_null(
        locatable: LocatableAttrs,
        null_flavour_code: &str,
    ) -> Result<Self, ParseError> {
        let null_flavour = terminology::null_flavour::GROUP
            .coded_text(null_flavour_code)
            .ok_or_else(|| ParseError::invariant("ELEMENT", "Inv_null_flavour_valid"))?;
        Ok(Self {
            locatable,
            value: None,
            null_flavour: Some(null_flavour),
            null_reason: None,
        })
    }

    /// Adds a specific reason to a null element.
    ///
    /// # Errors
    ///
    /// Returns [`ParseError`] if the element has a value
    /// (`Null_reason_valid`): a reason for absence on a present value is a
    /// contradiction, and the value is the part a reader will act on.
    ///
    /// # Examples
    ///
    /// ```
    /// use openehr::rm::common::LocatableAttrs;
    /// use openehr::rm::data_structures::Element;
    /// use openehr::rm::data_types::{DataValue, DvQuantity, DvText};
    /// use openehr::terminology::null_flavour;
    ///
    /// let at = || LocatableAttrs::named("Weight", "at0004");
    /// let reason = || DvText::new("Patient could not stand");
    ///
    /// let missing =
    ///     Element::new_null(at()?, null_flavour::UNKNOWN)?.with_null_reason(reason()?.into())?;
    /// assert!(missing.value().is_none());
    ///
    /// // A fifth null flavour cannot be invented.
    /// assert!(Element::new_null(at()?, "999").is_err());
    /// // A reason the value is absent, on a value that is present.
    /// let weighed = Element::new(at()?, DataValue::Quantity(DvQuantity::new(72.4, "kg")?));
    /// assert!(weighed.with_null_reason(reason()?.into()).is_err());
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn with_null_reason(mut self, reason: Text) -> Result<Self, ParseError> {
        if self.value.is_some() {
            return Err(ParseError::invariant("ELEMENT", "Inv_null_reason_valid"));
        }
        self.null_reason = Some(reason);
        Ok(self)
    }

    /// The value, if there is one.
    #[must_use]
    pub fn value(&self) -> Option<&DataValue> {
        self.value.as_deref()
    }

    /// Why there is no value.
    #[must_use]
    pub fn null_flavour(&self) -> Option<&DvCodedText> {
        self.null_flavour.as_ref()
    }

    /// A specific reason for the absence, beyond the flavour.
    #[must_use]
    pub fn null_reason(&self) -> Option<&Text> {
        self.null_reason.as_ref()
    }

    /// Whether the element has no value.
    #[must_use]
    pub fn is_null(&self) -> bool {
        self.value.is_none()
    }

    /// The null flavour's openEHR code, if the element is null.
    #[must_use]
    pub fn null_flavour_code(&self) -> Option<&str> {
        self.null_flavour
            .as_ref()
            .map(|f| f.defining_code().code_string())
    }

    /// Whether the value exists but is being withheld — `272｜masked｜`.
    ///
    /// Distinguished from every other null because it is the only one that
    /// says *there is something here*. A consent-filtered view produces masked
    /// elements, and a downstream reader must be able to tell that from an
    /// unanswered question.
    #[must_use]
    pub fn is_masked(&self) -> bool {
        self.null_flavour_code() == Some(terminology::null_flavour::MASKED)
    }
}

/// A branch node grouping other items.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Cluster {
    #[serde(flatten)]
    locatable: LocatableAttrs,
    items: Vec<Item>,
}

impl_locatable!(Cluster, "CLUSTER");

impl Cluster {
    /// Builds a cluster.
    ///
    /// # Errors
    ///
    /// Returns [`ParseError`] if the item list is empty (`Items_non_empty`). An
    /// empty cluster is a heading with nothing under it; openEHR's way to say
    /// "this section was not filled in" is a null [`Element`], which carries a
    /// reason.
    ///
    /// # Examples
    ///
    /// ```
    /// use openehr::rm::common::LocatableAttrs;
    /// use openehr::rm::data_structures::{Cluster, Element};
    /// use openehr::rm::data_types::{DataValue, DvText};
    /// use openehr::terminology::null_flavour;
    ///
    /// let at = |name: &str, node: &str| LocatableAttrs::named(name, node);
    /// let device = || at("Device", "openEHR-EHR-CLUSTER.device.v1");
    ///
    /// let serial = Element::new(at("Serial", "at0001")?, DataValue::Text(DvText::new("SN-1")?));
    /// assert!(Cluster::new(device()?, vec![serial.into()]).is_ok());
    /// // A heading with nothing under it.
    /// assert!(Cluster::new(device()?, vec![]).is_err());
    /// // "Not filled in" is said with a null element, which carries a reason.
    /// let unknown = Element::new_null(at("Serial", "at0001")?, null_flavour::UNKNOWN)?;
    /// assert!(Cluster::new(device()?, vec![unknown.into()]).is_ok());
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn new(locatable: LocatableAttrs, items: Vec<Item>) -> Result<Self, ParseError> {
        if items.is_empty() {
            return Err(ParseError::invariant("CLUSTER", "Items_non_empty"));
        }
        Ok(Self { locatable, items })
    }

    /// The contained items.
    #[must_use]
    pub fn items(&self) -> &[Item] {
        &self.items
    }
}

/// Either kind of item: a branch or a leaf.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "_type")]
// An ELEMENT holds a DATA_VALUE and is larger than a CLUSTER, which holds a
// Vec. Boxing the element would add an allocation per leaf of every clinical
// structure — the most numerous object there is.
#[allow(clippy::large_enum_variant)]
pub enum Item {
    /// A branch.
    #[serde(rename = "CLUSTER")]
    Cluster(Cluster),
    /// A leaf.
    #[serde(rename = "ELEMENT")]
    Element(Element),
}

impl Item {
    /// The openEHR class name, as it appears in `_type`.
    #[must_use]
    pub fn type_name(&self) -> &'static str {
        match self {
            Self::Cluster(_) => "CLUSTER",
            Self::Element(_) => "ELEMENT",
        }
    }

    /// The item's `archetype_node_id`.
    #[must_use]
    pub fn archetype_node_id(&self) -> &str {
        use crate::rm::common::Locatable as _;
        match self {
            Self::Cluster(c) => c.archetype_node_id(),
            Self::Element(e) => e.archetype_node_id(),
        }
    }

    /// The item's runtime name.
    #[must_use]
    pub fn name(&self) -> &Text {
        use crate::rm::common::Locatable as _;
        match self {
            Self::Cluster(c) => c.name(),
            Self::Element(e) => e.name(),
        }
    }

    /// Every [`Element`] at or under this item, in document order.
    ///
    /// ```
    /// use openehr::rm::common::LocatableAttrs;
    /// use openehr::rm::data_structures::{Cluster, Element, Item};
    /// use openehr::rm::data_types::{DataValue, DvCount};
    ///
    /// let leaf = |code: &str, n: i64| {
    ///     Item::Element(Element::new(
    ///         LocatableAttrs::named(code, code).unwrap(),
    ///         DataValue::Count(DvCount::new(n)),
    ///     ))
    /// };
    /// let tree = Item::Cluster(
    ///     Cluster::new(LocatableAttrs::named("group", "at0001").unwrap(), vec![
    ///         leaf("at0002", 1),
    ///         Item::Cluster(
    ///             Cluster::new(LocatableAttrs::named("sub", "at0003").unwrap(), vec![leaf("at0004", 2)])
    ///                 .unwrap(),
    ///         ),
    ///     ]).unwrap(),
    /// );
    /// assert_eq!(tree.elements().count(), 2);
    /// ```
    pub fn elements(&self) -> Box<dyn Iterator<Item = &Element> + '_> {
        match self {
            Self::Element(e) => Box::new(core::iter::once(e)),
            Self::Cluster(c) => Box::new(c.items().iter().flat_map(Item::elements)),
        }
    }
}

impl From<Cluster> for Item {
    fn from(v: Cluster) -> Self {
        Self::Cluster(v)
    }
}

impl From<Element> for Item {
    fn from(v: Element) -> Self {
        Self::Element(v)
    }
}

/// A structure holding exactly one element — a weight, a height.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ItemSingle {
    #[serde(flatten)]
    locatable: LocatableAttrs,
    item: Element,
}

impl_locatable!(ItemSingle, "ITEM_SINGLE");

impl ItemSingle {
    /// Builds a single-item structure.
    #[must_use]
    pub fn new(locatable: LocatableAttrs, item: Element) -> Self {
        Self { locatable, item }
    }

    /// The element.
    #[must_use]
    pub fn item(&self) -> &Element {
        &self.item
    }
}

/// An ordered list of named elements — the parts of an address, a panel of
/// results.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ItemList {
    #[serde(flatten)]
    locatable: LocatableAttrs,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    items: Vec<Element>,
}

impl_locatable!(ItemList, "ITEM_LIST");

impl ItemList {
    /// Builds a list.
    #[must_use]
    pub fn new(locatable: LocatableAttrs, items: Vec<Element>) -> Self {
        Self { locatable, items }
    }

    /// The elements.
    #[must_use]
    pub fn items(&self) -> &[Element] {
        &self.items
    }

    /// How many elements the list holds.
    #[must_use]
    pub fn item_count(&self) -> usize {
        self.items.len()
    }

    /// The first element whose runtime name matches.
    ///
    /// Matches on `name`, not `archetype_node_id`, because openEHR's
    /// `named_item` is about the runtime label — in a list built from a
    /// repeating archetype node, every item shares one node id and the names
    /// are what tell them apart.
    #[must_use]
    pub fn named_item(&self, name: &str) -> Option<&Element> {
        self.items.iter().find(|e| {
            use crate::rm::common::Locatable as _;
            e.name().value() == name
        })
    }
}

/// A table of elements: a list of rows, each a [`Cluster`] of cells.
///
/// ```
/// use openehr::rm::common::LocatableAttrs;
/// use openehr::rm::data_structures::{Cluster, Element, ItemTable};
/// use openehr::rm::data_types::{DataValue, DvCount};
///
/// let cell = |name: &str, n: i64| {
///     Element::new(LocatableAttrs::named(name, "at0002").unwrap(), DataValue::Count(DvCount::new(n))).into()
/// };
/// let row = |label: &str, a: i64, b: i64| {
///     Cluster::new(LocatableAttrs::named(label, "at0001").unwrap(), vec![cell("left", a), cell("right", b)])
///         .unwrap()
/// };
/// let table = ItemTable::new(
///     LocatableAttrs::named("Visual acuity", "at0000").unwrap(),
///     vec![row("Uncorrected", 6, 9), row("Corrected", 6, 6)],
/// );
/// assert_eq!(table.row_count(), 2);
/// assert_eq!(table.column_count(), 2);
/// assert!(table.element_at_cell(1, 0).is_some());
/// assert!(table.element_at_cell(2, 0).is_none());
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ItemTable {
    #[serde(flatten)]
    locatable: LocatableAttrs,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    rows: Vec<Cluster>,
}

impl_locatable!(ItemTable, "ITEM_TABLE");

impl ItemTable {
    /// Builds a table.
    #[must_use]
    pub fn new(locatable: LocatableAttrs, rows: Vec<Cluster>) -> Self {
        Self { locatable, rows }
    }

    /// The rows.
    #[must_use]
    pub fn rows(&self) -> &[Cluster] {
        &self.rows
    }

    /// How many rows the table has.
    #[must_use]
    pub fn row_count(&self) -> usize {
        self.rows.len()
    }

    /// How many columns the table has.
    ///
    /// Taken from the first row. openEHR's `ITEM_TABLE` is a *regular* table —
    /// every row has the same columns — and this crate does not enforce that
    /// on construction, so a ragged table reports the first row's width and
    /// [`ItemTable::is_regular`] reports the irregularity.
    #[must_use]
    pub fn column_count(&self) -> usize {
        self.rows.first().map_or(0, |r| r.items().len())
    }

    /// Whether every row has the same number of cells.
    #[must_use]
    pub fn is_regular(&self) -> bool {
        let width = self.column_count();
        self.rows.iter().all(|r| r.items().len() == width)
    }

    /// The element at a row and column, both zero-based.
    ///
    /// Zero-based, although openEHR's `element_at_cell_ij` is one-based: this
    /// is a Rust API and every other index in it is zero-based. Mixing the two
    /// conventions in one crate produces off-by-one bugs that read as correct.
    #[must_use]
    pub fn element_at_cell(&self, row: usize, column: usize) -> Option<&Element> {
        match self.rows.get(row)?.items().get(column)? {
            Item::Element(e) => Some(e),
            Item::Cluster(_) => None,
        }
    }
}

/// A tree of clusters and elements — the general-purpose structure, and the
/// one most archetypes use.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ItemTree {
    #[serde(flatten)]
    locatable: LocatableAttrs,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    items: Vec<Item>,
}

impl_locatable!(ItemTree, "ITEM_TREE");

impl ItemTree {
    /// Builds a tree.
    #[must_use]
    pub fn new(locatable: LocatableAttrs, items: Vec<Item>) -> Self {
        Self { locatable, items }
    }

    /// The top-level items.
    #[must_use]
    pub fn items(&self) -> &[Item] {
        &self.items
    }

    /// Every element in the tree, in document order.
    pub fn elements(&self) -> impl Iterator<Item = &Element> {
        self.items.iter().flat_map(Item::elements)
    }
}

/// Any of the four item structures.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "_type")]
// ITEM_SINGLE embeds an ELEMENT directly and the other three embed Vecs, so the
// variants differ in size by construction. See [`Item`] for why nothing here is
// boxed.
#[allow(clippy::large_enum_variant)]
pub enum ItemStructure {
    /// One element.
    #[serde(rename = "ITEM_SINGLE")]
    Single(ItemSingle),
    /// An ordered list of elements.
    #[serde(rename = "ITEM_LIST")]
    List(ItemList),
    /// A table.
    #[serde(rename = "ITEM_TABLE")]
    Table(ItemTable),
    /// A tree.
    #[serde(rename = "ITEM_TREE")]
    Tree(ItemTree),
}

impl ItemStructure {
    /// The openEHR class name, as it appears in `_type`.
    #[must_use]
    pub fn type_name(&self) -> &'static str {
        match self {
            Self::Single(_) => "ITEM_SINGLE",
            Self::List(_) => "ITEM_LIST",
            Self::Table(_) => "ITEM_TABLE",
            Self::Tree(_) => "ITEM_TREE",
        }
    }

    /// The locatable attributes.
    #[must_use]
    pub fn locatable(&self) -> &LocatableAttrs {
        use crate::rm::common::Locatable as _;
        match self {
            Self::Single(s) => s.locatable(),
            Self::List(s) => s.locatable(),
            Self::Table(s) => s.locatable(),
            Self::Tree(s) => s.locatable(),
        }
    }

    /// The archetype and template that shaped this node, present only at an
    /// archetype root. A dispatcher of its own, not `self.locatable()
    /// .archetype_details()` — see [`crate::rm::ehr::Entry::archetype_details`]
    /// for why.
    #[must_use]
    pub fn archetype_details(&self) -> Option<&crate::rm::common::Archetyped> {
        use crate::rm::common::Locatable as _;
        match self {
            Self::Single(s) => s.archetype_details(),
            Self::List(s) => s.archetype_details(),
            Self::Table(s) => s.archetype_details(),
            Self::Tree(s) => s.archetype_details(),
        }
    }

    /// Every element in the structure, in document order.
    ///
    /// The one traversal that works across all four shapes, which is what
    /// de-identification and value extraction both need.
    pub fn elements(&self) -> Box<dyn Iterator<Item = &Element> + '_> {
        match self {
            Self::Single(s) => Box::new(core::iter::once(s.item())),
            Self::List(s) => Box::new(s.items().iter()),
            Self::Table(s) => Box::new(
                s.rows()
                    .iter()
                    .flat_map(|r| r.items().iter().flat_map(Item::elements)),
            ),
            Self::Tree(s) => Box::new(s.elements()),
        }
    }
}

impl From<ItemSingle> for ItemStructure {
    fn from(v: ItemSingle) -> Self {
        Self::Single(v)
    }
}

impl From<ItemList> for ItemStructure {
    fn from(v: ItemList) -> Self {
        Self::List(v)
    }
}

impl From<ItemTable> for ItemStructure {
    fn from(v: ItemTable) -> Self {
        Self::Table(v)
    }
}

impl From<ItemTree> for ItemStructure {
    fn from(v: ItemTree) -> Self {
        Self::Tree(v)
    }
}

/// An observation at a single instant.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PointEvent {
    #[serde(flatten)]
    locatable: LocatableAttrs,
    time: DvDateTime,
    // Boxed for deserializer frame size; see the note on
    // `LocatableAttrs::archetype_details` and spec/audit.md A-03.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    state: Option<Box<ItemStructure>>,
    data: ItemStructure,
}

impl_locatable!(PointEvent, "POINT_EVENT");

impl PointEvent {
    /// Builds a point event.
    #[must_use]
    pub fn new(locatable: LocatableAttrs, time: DvDateTime, data: ItemStructure) -> Self {
        Self {
            locatable,
            time,
            state: None,
            data,
        }
    }

    /// Records the subject's state at the time — resting, standing, exercising.
    ///
    /// `state` is not decoration: a blood pressure of 150/95 standing and the
    /// same value lying down are different findings, and openEHR separates
    /// `state` from `data` so the distinction survives into every consumer.
    #[must_use]
    pub fn with_state(mut self, state: ItemStructure) -> Self {
        self.state = Some(Box::new(state));
        self
    }

    /// When the observation was made.
    #[must_use]
    pub fn time(&self) -> &DvDateTime {
        &self.time
    }

    /// The observed data.
    #[must_use]
    pub fn data(&self) -> &ItemStructure {
        &self.data
    }

    /// The subject's state at the time.
    #[must_use]
    pub fn state(&self) -> Option<&ItemStructure> {
        self.state.as_deref()
    }
}

/// An observation summarising a span of time.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IntervalEvent {
    #[serde(flatten)]
    locatable: LocatableAttrs,
    time: DvDateTime,
    // Boxed for deserializer frame size; see the note on
    // `LocatableAttrs::archetype_details` and spec/audit.md A-03.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    state: Option<Box<ItemStructure>>,
    data: ItemStructure,
    width: DvDuration,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    sample_count: Option<i64>,
    math_function: DvCodedText,
}

impl_locatable!(IntervalEvent, "INTERVAL_EVENT");

impl IntervalEvent {
    /// Builds an interval event.
    ///
    /// # Errors
    ///
    /// Returns [`ParseError`] if the math-function code is not in the
    /// `event_math_function` group, or if `width` is negative. A negative width
    /// would put the interval's start after its end.
    ///
    /// # Examples
    ///
    /// ```
    /// use openehr::rm::common::LocatableAttrs;
    /// use openehr::rm::data_structures::{IntervalEvent, ItemStructure, ItemTree};
    /// use openehr::rm::data_types::{DvDateTime, DvDuration};
    /// use openehr::terminology::event_math_function;
    ///
    /// let data = || -> Result<ItemStructure, Box<dyn std::error::Error>> {
    ///     Ok(ItemTree::new(LocatableAttrs::named("Tree", "at0003")?, vec![]).into())
    /// };
    /// let event = |width: &str, function: &str| -> Result<_, Box<dyn std::error::Error>> {
    ///     Ok(IntervalEvent::new(
    ///         LocatableAttrs::named("24 hour average", "at0002")?,
    ///         DvDateTime::new("2024-05-17T09:00:00Z")?,
    ///         data()?,
    ///         DvDuration::new(width)?,
    ///         function,
    ///     ))
    /// };
    /// assert!(event("PT24H", event_math_function::MEAN)?.is_ok());
    /// // The end of the interval would come before its start.
    /// assert!(event("-PT24H", event_math_function::MEAN)?.is_err());
    /// // A summary that does not say what it computed.
    /// assert!(event("PT24H", "999")?.is_err());
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn new(
        locatable: LocatableAttrs,
        time: DvDateTime,
        data: ItemStructure,
        width: DvDuration,
        math_function_code: &str,
    ) -> Result<Self, ParseError> {
        if width.value().is_negative() {
            return Err(ParseError::invariant(
                "INTERVAL_EVENT",
                "Width_non_negative",
            ));
        }
        let math_function = terminology::event_math_function::GROUP
            .coded_text(math_function_code)
            .ok_or_else(|| ParseError::invariant("INTERVAL_EVENT", "Math_function_validity"))?;
        Ok(Self {
            locatable,
            time,
            state: None,
            data,
            width,
            sample_count: None,
            math_function,
        })
    }

    /// Records how many samples the summary was computed from.
    #[must_use]
    pub fn with_sample_count(mut self, count: i64) -> Self {
        self.sample_count = Some(count);
        self
    }

    /// The **end** of the interval — see the module header.
    #[must_use]
    pub fn time(&self) -> &DvDateTime {
        &self.time
    }

    /// How long the interval is.
    #[must_use]
    pub fn width(&self) -> &DvDuration {
        &self.width
    }

    /// What the summary computes.
    #[must_use]
    pub fn math_function(&self) -> &DvCodedText {
        &self.math_function
    }

    /// The summarised data.
    #[must_use]
    pub fn data(&self) -> &ItemStructure {
        &self.data
    }

    /// The subject's state over the interval.
    #[must_use]
    pub fn state(&self) -> Option<&ItemStructure> {
        self.state.as_deref()
    }

    /// How many samples the summary came from.
    #[must_use]
    pub fn sample_count(&self) -> Option<i64> {
        self.sample_count
    }

    /// The start of the interval: `time - width`.
    ///
    /// # Errors
    ///
    /// Returns [`crate::Error::Unsupported`] when `width` contains years or
    /// months. Subtracting a calendar duration from an instant needs a calendar
    /// — one month before 31 March is 28 February — and this crate does not
    /// carry one. Returning an approximation would place a clinical event on
    /// the wrong day, silently, in the direction nobody checks.
    ///
    /// # Examples
    ///
    /// ```
    /// use openehr::rm::common::LocatableAttrs;
    /// use openehr::rm::data_structures::{IntervalEvent, ItemList, ItemStructure};
    /// use openehr::rm::data_types::{DvDateTime, DvDuration};
    /// use openehr::terminology::event_math_function;
    ///
    /// let mean_over = |width: &str| -> Result<IntervalEvent, Box<dyn std::error::Error>> {
    ///     let at = |name: &str| LocatableAttrs::named(name, "at0002");
    ///     Ok(IntervalEvent::new(
    ///         at("Mean")?,
    ///         DvDateTime::new("2024-03-31T12:00:00Z")?,
    ///         ItemStructure::List(ItemList::new(at("readings")?, vec![])),
    ///         DvDuration::new(width)?,
    ///         event_math_function::MEAN,
    ///     )?)
    /// };
    ///
    /// let start = mean_over("PT2H")?.interval_start_time()?;
    /// assert_eq!(start.as_str(), "2024-03-31T10:00:00Z");
    /// // "One month before 31 March" needs a calendar, and is refused rather
    /// // than approximated.
    /// assert!(mean_over("P1M")?.interval_start_time().is_err());
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn interval_start_time(&self) -> Result<DvDateTime, crate::Error> {
        let width = self.width.value();
        if width.years() > 0 || width.months() > 0 {
            return Err(crate::Error::Unsupported {
                what: "INTERVAL_EVENT.interval_start_time with a calendar-month or -year width",
                spec_ref: "spec/04-data-structures.md R4.16",
            });
        }
        // A time stands only on a full date (`iso8601::DateTime`), so the month
        // and the day are missing only where the time is.
        let date = self.time.value().date();
        let (Some(time), Some(month), Some(day)) =
            (self.time.value().time(), date.month(), date.day())
        else {
            return Err(crate::Error::Unsupported {
                what: "INTERVAL_EVENT.interval_start_time on a date with no time of day",
                spec_ref: "spec/04-data-structures.md R4.16",
            });
        };
        // A width whose exact length is unknown has no start time to derive.
        let seconds = width.exact_seconds().ok_or(crate::Error::Unsupported {
            what: "INTERVAL_EVENT.interval_start_time with a width that is negative or beyond the range of seconds this crate can count",
            spec_ref: "spec/04-data-structures.md R4.16",
        })?;
        let start = subtract_seconds((date.year(), month, day), time, seconds)?;
        DvDateTime::new(&start).map_err(Into::into)
    }
}

const SECONDS_PER_MINUTE: i64 = 60;
const SECONDS_PER_HOUR: i64 = 3_600;
const SECONDS_PER_DAY: i64 = 86_400;

/// Subtracts an exact width, whole seconds and the digits of a fraction, from a
/// date and time, in the value's own zone, and formats the result.
///
/// In decimal digits, not floating point: `03` less `1.5` is `01.5`. Until
/// `lib:A-167` the time's fraction was dropped and the width was rounded, so it
/// answered `01`.
fn subtract_seconds(
    (mut y, mut m, mut d): (i32, u8, u8),
    time: &iso8601::Time,
    (width, width_fraction): (i64, &str),
) -> Result<String, crate::Error> {
    // No fallback is declared for a figure that overflows (RCA-DECL-5): the
    // start of the interval is refused, never placed on a guessed day.
    let out_of_range = || crate::Error::Unsupported {
        what: "INTERVAL_EVENT.interval_start_time outside the range this crate can compute",
        spec_ref: "spec/04-data-structures.md R4.16",
    };
    // Fallback: 0 — a time written to the hour or the minute has no minutes or
    // seconds, so they are zero (ISO 8601 reduced precision; `hh` is `hh:00:00`).
    let minute = i64::from(time.minute().unwrap_or(0));
    let second = i64::from(time.second().unwrap_or(0));
    let total = i64::from(time.hour())
        .checked_mul(SECONDS_PER_HOUR)
        .and_then(|t| t.checked_add(minute.checked_mul(SECONDS_PER_MINUTE)?))
        .and_then(|t| t.checked_add(second))
        .ok_or_else(out_of_range)?;
    let mut remaining = total.checked_sub(width).ok_or_else(out_of_range)?;
    // Both fractions as whole counts of the finer one's last digit. A fraction
    // too long to count this way is refused, never shortened.
    let time_fraction = time.fraction().unwrap_or("");
    let digits = time_fraction.len().max(width_fraction.len());
    let count = |fraction: &str| format!("{fraction:0<digits$}").parse::<u128>().ok();
    let fraction = if digits == 0 {
        String::new()
    } else {
        let (Some(from), Some(less)) = (count(time_fraction), count(width_fraction)) else {
            return Err(out_of_range());
        };
        let left = if let Some(left) = from.checked_sub(less) {
            left
        } else {
            // Borrow one second.
            remaining = remaining.checked_sub(1).ok_or_else(out_of_range)?;
            u32::try_from(digits)
                .ok()
                .and_then(|digits| 10_u128.checked_pow(digits))
                .and_then(|second| second.checked_add(from))
                .and_then(|from| from.checked_sub(less))
                .ok_or_else(out_of_range)?
        };
        format!(".{left:0>digits$}")
    };
    while remaining < 0 {
        remaining = remaining
            .checked_add(SECONDS_PER_DAY)
            .ok_or_else(out_of_range)?;
        d = d.checked_sub(1).ok_or_else(out_of_range)?;
        if d == 0 {
            m = m.checked_sub(1).ok_or_else(out_of_range)?;
            if m == 0 {
                m = 12;
                y = y.checked_sub(1).ok_or_else(out_of_range)?;
                // A `DV_DATE_TIME` year is four digits, so a start before 0000
                // cannot be written. It is refused here, not reached a day at
                // a time: without this, `PT9000000000000000000S` walked back
                // about 10^12 days to `i32`'s floor, 395 s of CPU in a
                // release build, before refusing anyway (`R4.16a`,
                // `lib:A-164`). From year 9999 the walk is now at most
                // 3.7 million days.
                if y < 0 {
                    return Err(out_of_range());
                }
            }
            d = iso8601::days_in_month(y, m);
        }
    }
    let offset = time.offset().map_or_else(String::new, |o| o.to_string());
    Ok(format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}{fraction}{offset}",
        remaining / 3600,
        (remaining % 3600) / 60,
        remaining % 60
    ))
}

/// Either kind of event.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "_type")]
// An INTERVAL_EVENT adds a width, a sample count, and a math function. See
// [`Item`] for why nothing here is boxed.
#[allow(clippy::large_enum_variant)]
pub enum Event {
    /// An instant.
    #[serde(rename = "POINT_EVENT")]
    Point(PointEvent),
    /// A summarised span.
    #[serde(rename = "INTERVAL_EVENT")]
    Interval(IntervalEvent),
}

impl Event {
    /// The openEHR class name, as it appears in `_type`.
    #[must_use]
    pub fn type_name(&self) -> &'static str {
        match self {
            Self::Point(_) => "POINT_EVENT",
            Self::Interval(_) => "INTERVAL_EVENT",
        }
    }

    /// The event's time. For an interval event this is the interval's **end**.
    #[must_use]
    pub fn time(&self) -> &DvDateTime {
        match self {
            Self::Point(e) => e.time(),
            Self::Interval(e) => e.time(),
        }
    }

    /// The event's data.
    #[must_use]
    pub fn data(&self) -> &ItemStructure {
        match self {
            Self::Point(e) => e.data(),
            Self::Interval(e) => e.data(),
        }
    }

    /// The subject's state during the event.
    #[must_use]
    pub fn state(&self) -> Option<&ItemStructure> {
        match self {
            Self::Point(e) => e.state(),
            Self::Interval(e) => e.state(),
        }
    }

    /// The locatable attributes.
    #[must_use]
    pub fn locatable(&self) -> &LocatableAttrs {
        use crate::rm::common::Locatable as _;
        match self {
            Self::Point(e) => e.locatable(),
            Self::Interval(e) => e.locatable(),
        }
    }

    /// The archetype and template that shaped this node, present only at an
    /// archetype root. A dispatcher of its own, not `self.locatable()
    /// .archetype_details()` — see [`crate::rm::ehr::Entry::archetype_details`]
    /// for why.
    #[must_use]
    pub fn archetype_details(&self) -> Option<&crate::rm::common::Archetyped> {
        use crate::rm::common::Locatable as _;
        match self {
            Self::Point(e) => e.archetype_details(),
            Self::Interval(e) => e.archetype_details(),
        }
    }
}

impl From<PointEvent> for Event {
    fn from(v: PointEvent) -> Self {
        Self::Point(v)
    }
}

impl From<IntervalEvent> for Event {
    fn from(v: IntervalEvent) -> Self {
        Self::Interval(v)
    }
}

/// A time series of events sharing one structure.
///
/// ```
/// use openehr::rm::common::LocatableAttrs;
/// use openehr::rm::data_structures::{Element, History, ItemSingle, PointEvent};
/// use openehr::rm::data_types::{DataValue, DvDateTime, DvQuantity};
///
/// let reading = |t: &str, v: f64| {
///     let data = ItemSingle::new(
///         LocatableAttrs::named("reading", "at0003").unwrap(),
///         Element::new(
///             LocatableAttrs::named("Systolic", "at0004").unwrap(),
///             DataValue::Quantity(DvQuantity::new(v, "mm[Hg]").unwrap()),
///         ),
///     );
///     PointEvent::new(
///         LocatableAttrs::named("any event", "at0006").unwrap(),
///         DvDateTime::new(t).unwrap(),
///         data.into(),
///     ).into()
/// };
///
/// let history = History::new(
///     LocatableAttrs::named("Event Series", "at0001").unwrap(),
///     DvDateTime::new("2026-07-31T09:00:00Z").unwrap(),
///     vec![reading("2026-07-31T09:00:00Z", 184.0), reading("2026-07-31T09:05:00Z", 176.0)],
///     None,
/// ).unwrap();
/// assert_eq!(history.events().len(), 2);
/// assert!(!history.is_periodic());
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct History {
    #[serde(rename = "_type", default)]
    rm_type: HistoryTag,
    #[serde(flatten)]
    locatable: LocatableAttrs,
    origin: DvDateTime,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    period: Option<DvDuration>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    duration: Option<DvDuration>,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    events: Vec<Event>,
    // Boxed for deserializer frame size; see the note on
    // `LocatableAttrs::archetype_details` and spec/audit.md A-03.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    summary: Option<Box<ItemStructure>>,
}

impl_locatable!(History, "HISTORY");

impl History {
    /// Builds a history.
    ///
    /// # Errors
    ///
    /// Returns [`ParseError`] if both `events` and `summary` are absent
    /// (`Events_valid`, `lib:R4.11`).
    ///
    /// # Examples
    ///
    /// ```
    /// use openehr::rm::common::LocatableAttrs;
    /// use openehr::rm::data_structures::{History, ItemList, ItemStructure};
    /// use openehr::rm::data_types::DvDateTime;
    ///
    /// let series = LocatableAttrs::named("Series", "at0001")?;
    /// let origin = DvDateTime::new("2026-07-31T09:00:00Z")?;
    /// let error = History::new(series.clone(), origin.clone(), vec![], None).unwrap_err();
    /// assert_eq!(error.reason, "Events_valid");
    ///
    /// // A summary alone is enough when individual readings are unavailable.
    /// let summary = ItemStructure::List(ItemList::new(LocatableAttrs::named("Summary", "at0002")?, vec![]));
    /// let history = History::new(series, origin, vec![], Some(summary))?;
    /// assert!(history.events().is_empty() && history.summary().is_some());
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn new(
        locatable: LocatableAttrs,
        origin: DvDateTime,
        events: Vec<Event>,
        summary: Option<ItemStructure>,
    ) -> Result<Self, ParseError> {
        if events.is_empty() && summary.is_none() {
            return Err(ParseError::invariant("HISTORY", "Events_valid"));
        }
        Ok(Self {
            rm_type: HistoryTag,
            locatable,
            origin,
            period: None,
            duration: None,
            events,
            summary: summary.map(Box::new),
        })
    }

    /// Declares the series periodic and states its period.
    ///
    /// # Errors
    ///
    /// Returns [`ParseError`] if the period is zero or negative. A period of
    /// zero describes an infinite number of samples at one instant.
    ///
    /// # Examples
    ///
    /// ```
    /// use openehr::rm::common::LocatableAttrs;
    /// use openehr::rm::data_structures::{History, ItemList, ItemStructure, PointEvent};
    /// use openehr::rm::data_types::{DvDateTime, DvDuration};
    ///
    /// let series = || -> Result<History, Box<dyn std::error::Error>> {
    ///     let at = |name: &str, node: &str| LocatableAttrs::named(name, node);
    ///     let reading = PointEvent::new(
    ///         at("any event", "at0002")?,
    ///         DvDateTime::new("2024-05-17T09:15:00Z")?,
    ///         ItemStructure::List(ItemList::new(at("readings", "at0003")?, vec![])),
    ///     );
    ///     let origin = DvDateTime::new("2024-05-17T09:00:00Z")?;
    ///     Ok(History::new(at("Series", "at0001")?, origin, vec![reading.into()], None)?)
    /// };
    ///
    /// let every_quarter_hour = series()?.with_period(DvDuration::new("PT15M")?)?;
    /// assert!(every_quarter_hour.is_periodic());
    /// assert!(series()?.with_period(DvDuration::new("PT0S")?).is_err());
    /// assert!(series()?.with_period(DvDuration::new("-PT15M")?).is_err());
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn with_period(mut self, period: DvDuration) -> Result<Self, ParseError> {
        if period.value().is_negative() || period.value().is_zero() {
            return Err(ParseError::invariant("HISTORY", "Periodic_validity"));
        }
        self.period = Some(period);
        Ok(self)
    }

    /// States how long the series covers.
    #[must_use]
    pub fn with_duration(mut self, duration: DvDuration) -> Self {
        self.duration = Some(duration);
        self
    }

    /// The zero point the events are offset from.
    #[must_use]
    pub fn origin(&self) -> &DvDateTime {
        &self.origin
    }

    /// The events.
    #[must_use]
    pub fn events(&self) -> &[Event] {
        &self.events
    }

    /// The aggregate over the whole series, if any.
    #[must_use]
    pub fn summary(&self) -> Option<&ItemStructure> {
        self.summary.as_deref()
    }

    /// The sampling period, if the series is periodic.
    #[must_use]
    pub fn period(&self) -> Option<&DvDuration> {
        self.period.as_ref()
    }

    /// How long the series covers, if recorded.
    #[must_use]
    pub fn duration(&self) -> Option<&DvDuration> {
        self.duration.as_ref()
    }

    /// An event's offset from the history's `origin`, as a number of seconds.
    ///
    /// openEHR defines `EVENT.offset` as `time.diff(parent.origin)` — a
    /// *computed* value, not a stored one, which is why it lives on the history
    /// here rather than on the event: an `EVENT` in this crate does not hold a
    /// back-pointer to its parent.
    ///
    /// Returns `None` where the difference is not established (see
    /// [`crate::base::iso8601::DateTime::diff_seconds`]) or is not a whole
    /// number of seconds: 1.2 seconds is not 1 (`R4.12c`, `lib:A-167`).
    #[must_use]
    pub fn offset_seconds(&self, event: &Event) -> Option<i64> {
        let (time, origin) = (event.time().value(), self.origin.value());
        time.same_fraction(origin)
            .then(|| time.diff_seconds(origin))?
    }

    /// Whether every event falls on a multiple of the declared period.
    ///
    /// openEHR's `period_consistency`:
    /// `is_periodic implies events.for_all (e | e.offset.to_seconds.mod(period.to_seconds) = 0)`.
    ///
    /// Returns `None` when the question does not arise or cannot be answered:
    /// the series is not periodic, the period is not a whole number of seconds,
    /// or some event's offset is not established. `Some(false)` is a real
    /// finding — a series declared periodic whose samples are not on the period
    /// is not periodic, and software that resamples or graphs it on the
    /// strength of that declaration will draw the wrong picture.
    #[must_use]
    pub fn is_period_consistent(&self) -> Option<bool> {
        // A calendar period — months or years — has no fixed length in
        // seconds, so the modulo is not defined. Refuse rather than approximate
        // (`R4.16` takes the same position on interval widths). A period that is
        // not a whole number of seconds in `i64` is "cannot be answered"
        // (`None`) too, not a rounded or saturated one.
        let (period, fraction) = self.period.as_ref()?.value().exact_seconds()?;
        if period == 0 || !fraction.is_empty() {
            return None;
        }
        let mut all = true;
        for event in &self.events {
            let offset = self.offset_seconds(event)?;
            // `checked_rem` is `None` only for `i64::MIN % -1`: unknown, not zero.
            if offset.checked_rem(period)? != 0 {
                all = false;
            }
        }
        Some(all)
    }

    /// Whether the series is periodic.
    ///
    /// openEHR's invariant is `is_periodic xor period = Void`, so this is
    /// exactly "a period was declared" and not a heuristic over the event
    /// times. Inferring periodicity from timestamps would report a series as
    /// periodic because two nurses happened to chart on the hour.
    #[must_use]
    pub fn is_periodic(&self) -> bool {
        self.period.is_some()
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    use crate::rm::data_types::{DvCount, DvQuantity};

    /// An item that is a cluster answers its identity as an element does; a
    /// table cell that is a cluster is not an element; and both kinds of event
    /// answer every accessor from the event they wrap.
    #[test]
    fn items_and_events_dispatch_to_the_kind_they_wrap() {
        let el = r#"{"_type":"ELEMENT","name":{"value":"e"},"archetype_node_id":"at0004",
                     "value":{"_type":"DV_COUNT","magnitude":1}}"#;
        let cluster: Item = serde_json::from_str(&format!(
            r#"{{"_type":"CLUSTER","name":{{"value":"c"}},"archetype_node_id":"at0003","items":[{el}]}}"#
        ))
        .unwrap();
        assert_eq!(cluster.archetype_node_id(), "at0003");
        assert_eq!(cluster.name().value(), "c");

        let table: ItemTable = serde_json::from_str(&format!(
            r#"{{"name":{{"value":"t"}},"archetype_node_id":"at0001","rows":[
                {{"name":{{"value":"r"}},"archetype_node_id":"at0002","items":[
                {{"_type":"CLUSTER","name":{{"value":"c"}},"archetype_node_id":"at0003","items":[{el}]}}]}}]}}"#
        ))
        .unwrap();
        assert!(table.element_at_cell(0, 0).is_none());

        let data = r#""data":{"_type":"ITEM_SINGLE","name":{"value":"d"},"archetype_node_id":"at0005",
                              "item":{"_type":"ELEMENT","name":{"value":"e"},"archetype_node_id":"at0006",
                              "value":{"_type":"DV_COUNT","magnitude":1}}}"#;
        let state = data.replace("\"data\"", "\"state\"");
        let head = r#""name":{"value":"ev"},"archetype_node_id":"at0007",
                       "time":{"value":"2026-08-01T09:00:00Z"}"#;
        let point: Event = serde_json::from_str(&format!(
            r#"{{"_type":"POINT_EVENT",{head},{data},{state}}}"#
        ))
        .unwrap();
        let interval: Event = serde_json::from_str(&format!(
            r#"{{"_type":"INTERVAL_EVENT",{head},{data},{state},"width":{{"value":"PT5M"}},
                "math_function":{{"value":"mean","defining_code":
                  {{"terminology_id":{{"value":"openehr"}},"code_string":"146"}}}}}}"#
        ))
        .unwrap();
        for (event, name) in [(&point, "POINT_EVENT"), (&interval, "INTERVAL_EVENT")] {
            assert_eq!(event.type_name(), name);
            assert_eq!(event.data().type_name(), "ITEM_SINGLE");
            assert!(event.state().is_some());
            assert_eq!(event.locatable().archetype_node_id(), "at0007");
            assert!(event.archetype_details().is_none());
        }
    }

    /// A width whose start falls outside the calendar this crate can compute
    /// is refused, never placed on a guessed day.
    #[test]
    fn an_interval_start_beyond_the_calendar_is_refused() {
        let data = ItemSingle::new(attrs("d", "at0002"), count_element("v", 1)).into();
        let event = IntervalEvent::new(
            attrs("huge", "at0006"),
            DvDateTime::new("2026-07-31T08:00:00Z").unwrap(),
            data,
            DvDuration::new("P800000D").unwrap(),
            terminology::event_math_function::TOTAL,
        )
        .unwrap();
        assert!(event.interval_start_time().is_err());
    }

    /// Every `ITEM_STRUCTURE` shape, decoded from JSON, answers the same
    /// questions through the enum as through its own type.
    #[test]
    fn every_item_structure_shape_dispatches_its_accessors() {
        let el = r#"{"_type":"ELEMENT","name":{"value":"e"},"archetype_node_id":"at0002",
                     "value":{"_type":"DV_COUNT","magnitude":1}}"#;
        let head = r#""name":{"value":"s"},"archetype_node_id":"at0001""#;
        let shapes = [
            (
                format!(r#"{{"_type":"ITEM_SINGLE",{head},"item":{el}}}"#),
                "ITEM_SINGLE",
                1,
            ),
            (
                format!(r#"{{"_type":"ITEM_LIST",{head},"items":[{el},{el}]}}"#),
                "ITEM_LIST",
                2,
            ),
            (
                format!(
                    r#"{{"_type":"ITEM_TABLE",{head},"rows":[
                        {{"name":{{"value":"r"}},"archetype_node_id":"at0003","items":[{el}]}}]}}"#
                ),
                "ITEM_TABLE",
                1,
            ),
            (
                format!(r#"{{"_type":"ITEM_TREE",{head},"items":[{el}]}}"#),
                "ITEM_TREE",
                1,
            ),
        ];
        for (json, name, count) in shapes {
            let s: ItemStructure =
                serde_json::from_str(&json).unwrap_or_else(|e| panic!("{json}: {e}"));
            assert_eq!(s.type_name(), name);
            assert_eq!(s.locatable().name().value(), "s");
            assert!(s.archetype_details().is_none());
            assert_eq!(s.elements().count(), count, "{name}");
        }

        let table: ItemTable = serde_json::from_str(&format!(
            r#"{{{head},"rows":[{{"name":{{"value":"r"}},"archetype_node_id":"at0003",
                "items":[{{"_type":"CLUSTER","name":{{"value":"c"}},"archetype_node_id":"at0004",
                          "items":[{el}]}}]}}]}}"#
        ))
        .unwrap();
        assert!(
            table.element_at_cell(0, 0).is_none(),
            "a cluster is not an element"
        );
        let item: Item = table.rows()[0].items()[0].clone();
        assert_eq!(item.name().value(), "c");
        assert_eq!(item.archetype_node_id(), "at0004");
    }

    fn attrs(name: &str, node: &str) -> LocatableAttrs {
        LocatableAttrs::named(name, node).unwrap()
    }

    fn count_element(name: &str, n: i64) -> Element {
        Element::new(attrs(name, "at0001"), DataValue::Count(DvCount::new(n)))
    }

    #[test]
    fn an_element_is_valued_or_null_and_never_both() {
        let valued = count_element("x", 1);
        assert!(!valued.is_null());
        assert!(valued.null_flavour().is_none());

        let null =
            Element::new_null(attrs("x", "at0001"), terminology::null_flavour::UNKNOWN).unwrap();
        assert!(null.is_null());
        assert!(null.value().is_none());

        // A reason for absence cannot be attached to something present.
        assert!(
            valued
                .with_null_reason(Text::plain("because").unwrap())
                .is_err()
        );
    }

    #[test]
    fn the_four_null_flavours_stay_four() {
        // The failure this prevents: a pipeline mapping every null to `unknown`
        // and losing the distinction between "not asked" and "not applicable".
        let masked =
            Element::new_null(attrs("x", "at0001"), terminology::null_flavour::MASKED).unwrap();
        let unknown =
            Element::new_null(attrs("x", "at0001"), terminology::null_flavour::UNKNOWN).unwrap();
        assert!(masked.is_masked());
        assert!(!unknown.is_masked());
        assert_ne!(masked.null_flavour_code(), unknown.null_flavour_code());

        // And a flavour that is not one of the four is refused outright.
        assert!(Element::new_null(attrs("x", "at0001"), "999").is_err());
    }

    #[test]
    fn interval_start_time_is_derived_where_it_can_be_and_refused_where_it_cannot() {
        let data = ItemSingle::new(attrs("d", "at0002"), count_element("v", 1)).into();
        let event = IntervalEvent::new(
            attrs("8 hour output", "at0006"),
            DvDateTime::new("2026-07-31T08:00:00Z").unwrap(),
            data,
            DvDuration::new("PT8H").unwrap(),
            terminology::event_math_function::TOTAL,
        )
        .unwrap();
        assert_eq!(
            event.interval_start_time().unwrap().as_str(),
            "2026-07-31T00:00:00Z"
        );

        let data2 = ItemSingle::new(attrs("d", "at0002"), count_element("v", 1)).into();
        let calendar = IntervalEvent::new(
            attrs("monthly total", "at0006"),
            DvDateTime::new("2026-03-31T08:00:00Z").unwrap(),
            data2,
            DvDuration::new("P1M").unwrap(),
            terminology::event_math_function::TOTAL,
        )
        .unwrap();
        // One month before 31 March is 28 February, and no fixed number of
        // seconds produces that. The refusal is the correct answer.
        assert!(calendar.interval_start_time().is_err());

        // A month or a year is refused for being one, not for what it fails to
        // add up to later.
        for width in ["P1M", "P1Y"] {
            let mut event = calendar.clone();
            event.width = DvDuration::new(width).unwrap();
            let refusal = event.interval_start_time().unwrap_err().to_string();
            assert!(refusal.contains("calendar-month or -year"), "{refusal}");
        }
    }

    #[test]
    fn interval_start_time_crosses_a_day_boundary_correctly() {
        let data = ItemSingle::new(attrs("d", "at0002"), count_element("v", 1)).into();
        let event = IntervalEvent::new(
            attrs("overnight", "at0006"),
            DvDateTime::new("2026-03-01T06:00:00Z").unwrap(),
            data,
            DvDuration::new("PT12H").unwrap(),
            terminology::event_math_function::MEAN,
        )
        .unwrap();
        // Back across a month boundary in a non-leap year: 2026-02-28.
        assert_eq!(
            event.interval_start_time().unwrap().as_str(),
            "2026-02-28T18:00:00Z"
        );
    }

    #[test]
    fn a_history_needs_events_or_a_summary() {
        assert!(
            History::new(
                attrs("h", "at0001"),
                DvDateTime::new("2026-07-31T09:00:00Z").unwrap(),
                Vec::new(),
                None,
            )
            .is_err()
        );
    }

    #[test]
    fn element_traversal_reaches_every_leaf_of_every_structure() {
        let tree = ItemTree::new(
            attrs("t", "at0001"),
            vec![
                count_element("a", 1).into(),
                Cluster::new(attrs("c", "at0002"), vec![count_element("b", 2).into()])
                    .unwrap()
                    .into(),
            ],
        );
        assert_eq!(ItemStructure::Tree(tree).elements().count(), 2);

        let table = ItemTable::new(
            attrs("t", "at0001"),
            vec![
                Cluster::new(attrs("r", "at0002"), vec![count_element("a", 1).into()]).unwrap(),
                Cluster::new(attrs("r", "at0002"), vec![count_element("b", 2).into()]).unwrap(),
            ],
        );
        assert_eq!(ItemStructure::Table(table).elements().count(), 2);
    }

    #[test]
    fn structures_round_trip_with_their_type_tags() {
        let s = ItemStructure::Single(ItemSingle::new(
            attrs("s", "at0001"),
            Element::new(
                attrs("q", "at0002"),
                DataValue::Quantity(DvQuantity::new(1.0, "mg").unwrap()),
            ),
        ));
        let json = serde_json::to_string(&s).unwrap();
        assert!(json.contains(r#""_type":"ITEM_SINGLE""#), "{json}");
        let back: ItemStructure = serde_json::from_str(&json).unwrap();
        assert_eq!(back, s);
    }

    /// An `INTERVAL_EVENT` reports where its measurement window started.
    ///
    /// Fifteen mutants lived in this arithmetic and the calendar it used
    /// (`lib:A-09`): every term of the seconds total, the borrow loop that
    /// steps back over a day boundary, and — until `lib:A-33` — a **second
    /// copy** of the Gregorian leap rule that no test had ever run.
    ///
    /// `interval_start_time` is `time - width`: when a measurement began. A
    /// borrow that steps the wrong way puts a clinical event on the wrong day,
    /// which is the failure `R4.16` refuses to approximate for calendar widths
    /// and must not commit for exact ones either.
    ///
    /// `R4.16a`, `lib:A-164`: a start before year 0000 is refused when the
    /// walk reaches it, not after walking on to `i32`'s floor. Without the
    /// bound the first case took 395 s in a release build; this test then
    /// never finishes rather than failing, which is the defect it guards.
    #[test]
    fn a_start_before_year_zero_is_refused_where_it_is_reached() {
        let event = |time: &str, width: &str| {
            IntervalEvent::new(
                attrs("summary", "at0100"),
                DvDateTime::new(time).unwrap(),
                ItemTree::new(attrs("data", "at0101"), Vec::new()).into(),
                crate::rm::data_types::DvDuration::new(width).unwrap(),
                terminology::event_math_function::MEAN,
            )
            .unwrap()
        };
        let out_of_range = |time: &str, width: &str| {
            matches!(
                event(time, width).interval_start_time(),
                Err(crate::Error::Unsupported { what, spec_ref })
                    if what.contains("outside the range") && spec_ref.ends_with("R4.16")
            )
        };
        assert!(out_of_range(
            "2024-03-31T12:00:00Z",
            "PT9000000000000000000S"
        ));
        // The boundary itself, each side crossing a year: into 0000 is
        // written, out of it is not.
        assert_eq!(
            event("0001-01-01T00:00:00Z", "P1D")
                .interval_start_time()
                .unwrap()
                .as_str(),
            "0000-12-31T00:00:00Z"
        );
        assert!(out_of_range("0000-01-01T00:00:00Z", "P1D"));
    }

    /// The expected values are calendar arithmetic done by hand, not by
    /// running the function.
    #[test]
    #[allow(
        clippy::too_many_lines,
        reason = "one mutation-focused calendar story keeps its boundary cases together"
    )]
    fn an_interval_event_reports_when_its_window_opened() {
        let event = |time: &str, width: &str| {
            IntervalEvent::new(
                attrs("summary", "at0100"),
                DvDateTime::new(time).unwrap(),
                ItemTree::new(attrs("data", "at0101"), Vec::new()).into(),
                crate::rm::data_types::DvDuration::new(width).unwrap(),
                terminology::event_math_function::MEAN,
            )
            .unwrap()
        };
        let start = |time: &str, width: &str| {
            event(time, width)
                .interval_start_time()
                .unwrap_or_else(|e| panic!("{time} - {width}: {e}"))
                .as_str()
                .to_owned()
        };

        // Within the day: each component of the seconds total on its own, so
        // no other term can carry the result.
        //
        // The event time itself must carry non-zero minutes *and* seconds, or
        // the `+ minute` and `+ second` terms are added to zero and a `-` is
        // indistinguishable. Every case below with a `:00:00` time leaves that
        // term free, which is how the seconds term survived a first pass.
        assert_eq!(
            start("2026-08-03T12:34:56Z", "PT1H"),
            "2026-08-03T11:34:56Z"
        );
        assert_eq!(
            start("2026-08-03T12:34:56Z", "PT30S"),
            "2026-08-03T12:34:26Z"
        );
        assert_eq!(
            start("2026-08-03T00:00:30Z", "PT1M"),
            "2026-08-02T23:59:30Z"
        );
        assert_eq!(
            start("2026-08-03T12:00:00Z", "PT1H"),
            "2026-08-03T11:00:00Z"
        );
        assert_eq!(
            start("2026-08-03T12:00:00Z", "PT30M"),
            "2026-08-03T11:30:00Z"
        );
        assert_eq!(
            start("2026-08-03T12:00:00Z", "PT45S"),
            "2026-08-03T11:59:15Z"
        );
        assert_eq!(
            start("2026-08-03T12:00:00Z", "PT0S"),
            "2026-08-03T12:00:00Z"
        );

        // Across a day boundary, which is the borrow loop.
        assert_eq!(
            start("2026-08-03T00:30:00Z", "PT1H"),
            "2026-08-02T23:30:00Z"
        );
        assert_eq!(start("2026-08-03T12:00:00Z", "P1D"), "2026-08-02T12:00:00Z");
        // Several days, so the loop runs more than once.
        assert_eq!(start("2026-08-03T12:00:00Z", "P5D"), "2026-07-29T12:00:00Z");

        // Across a month boundary — this is what `days_in_month` is for, and
        // the length of the *previous* month is what matters.
        assert_eq!(start("2026-08-01T12:00:00Z", "P1D"), "2026-07-31T12:00:00Z");
        assert_eq!(start("2026-03-01T12:00:00Z", "P1D"), "2026-02-28T12:00:00Z");
        // A leap year: 2024-02 has 29 days.
        assert_eq!(start("2024-03-01T12:00:00Z", "P1D"), "2024-02-29T12:00:00Z");
        // A century that is not a leap year: 1900-02 has 28. Dates of birth in
        // 1900 are still in live records, and the copied rule that got this
        // right was never run.
        assert_eq!(start("1900-03-01T12:00:00Z", "P1D"), "1900-02-28T12:00:00Z");
        // A century that is: 2000-02 has 29.
        assert_eq!(start("2000-03-01T12:00:00Z", "P1D"), "2000-02-29T12:00:00Z");

        // Across a year boundary.
        assert_eq!(
            start("2026-01-01T00:30:00Z", "PT1H"),
            "2025-12-31T23:30:00Z"
        );

        // The offset is carried through unchanged — the arithmetic is in the
        // value's own zone, so the wall-clock reading moves and the zone does
        // not.
        assert_eq!(
            start("2026-08-03T00:30:00+02:00", "PT1H"),
            "2026-08-02T23:30:00+02:00"
        );

        // A calendar width is refused rather than approximated (`R4.16`): one
        // month before 31 March is 28 February, and no fixed number of seconds
        // produces that.
        assert!(
            event("2026-03-31T12:00:00Z", "P1M")
                .interval_start_time()
                .is_err()
        );
        assert!(
            event("2026-03-31T12:00:00Z", "P1Y")
                .interval_start_time()
                .is_err()
        );
        // As is a date with no time of day.
        let dateless = IntervalEvent::new(
            attrs("summary", "at0100"),
            DvDateTime::new("2026-08-03").unwrap(),
            ItemTree::new(attrs("data", "at0101"), Vec::new()).into(),
            crate::rm::data_types::DvDuration::new("PT1H").unwrap(),
            terminology::event_math_function::MEAN,
        )
        .unwrap();
        assert!(dateless.interval_start_time().is_err());

        // A negative width would put the start after the end
        // (`Width_non_negative`).
        assert!(
            IntervalEvent::new(
                attrs("summary", "at0100"),
                DvDateTime::new("2026-08-03T12:00:00Z").unwrap(),
                ItemTree::new(attrs("data", "at0101"), Vec::new()).into(),
                crate::rm::data_types::DvDuration::new("-PT1H").unwrap(),
                terminology::event_math_function::MEAN,
            )
            .is_err()
        );

        // The optional attributes report what was recorded, not a constant.
        let plain = event("2026-08-03T12:00:00Z", "PT1H");
        assert_eq!(plain.sample_count(), None);
        assert_eq!(plain.state(), None);
        let summarised = event("2026-08-03T12:00:00Z", "PT1H").with_sample_count(12);
        assert_eq!(summarised.sample_count(), Some(12));

        // `state` has no builder on an INTERVAL_EVENT — it arrives only by
        // deserialization — so this is the one path that reads it back. It is
        // not decoration: a summary taken while the subject was exercising is a
        // different finding from the same numbers at rest.
        let json = serde_json::to_value(&summarised).expect("serialize");
        let mut with_state = json.as_object().expect("an object").clone();
        with_state.insert(
            "state".to_owned(),
            serde_json::to_value(ItemStructure::from(ItemTree::new(
                attrs("state", "at0102"),
                Vec::new(),
            )))
            .expect("serialize"),
        );
        let revived: IntervalEvent =
            serde_json::from_value(serde_json::Value::Object(with_state)).expect("deserialize");
        assert!(revived.state().is_some(), "a recorded state was dropped");
        assert_eq!(revived.sample_count(), Some(12));
    }

    /// The accessors on `ELEMENT`, `ITEM`, and `ITEM_LIST`.
    ///
    /// Nine mutants (`lib:A-09`). `Item::type_name` is what goes into `_type`
    /// in canonical JSON, so one wrong constant makes a `CLUSTER` deserialize
    /// as an `ELEMENT`; `archetype_node_id` is what every path predicate
    /// matches on; and `named_item`'s `==` could be `!=`, returning the first
    /// element that is *not* the one asked for.
    #[test]
    fn the_accessors_on_an_item_and_a_list_report_what_was_built() {
        use crate::rm::common::Locatable as _;

        // An absent value carries a flavour and, optionally, a reason. The two
        // are different fields: "not measured" and "the cuff was too small".
        let absent = Element::new_null(attrs("bp", "at0004"), "253").unwrap();
        assert!(absent.is_null());
        assert_eq!(absent.null_reason(), None);
        let excused = Element::new_null(attrs("bp", "at0004"), "253")
            .unwrap()
            .with_null_reason(Text::Plain(
                crate::rm::data_types::DvText::new("cuff too small").unwrap(),
            ))
            .unwrap();
        assert_eq!(
            excused.null_reason().map(Text::value),
            Some("cuff too small")
        );
        // A reason on a valued element is refused (`Inv_null_reason_valid`),
        // which is what makes the accessor's answer meaningful.
        assert!(
            count_element("x", 1)
                .with_null_reason(Text::Plain(
                    crate::rm::data_types::DvText::new("why").unwrap()
                ))
                .is_err()
        );

        // ITEM: the two variants must name themselves differently and report
        // their own node id.
        let element_item = Item::Element(count_element("systolic", 120));
        let cluster_item = Item::Cluster(
            Cluster::new(
                attrs("row", "at0500"),
                vec![Item::Element(count_element("cell", 1))],
            )
            .unwrap(),
        );
        assert_eq!(element_item.type_name(), "ELEMENT");
        assert_eq!(cluster_item.type_name(), "CLUSTER");
        assert_ne!(element_item.type_name(), cluster_item.type_name());
        assert_eq!(element_item.archetype_node_id(), "at0001");
        assert_eq!(cluster_item.archetype_node_id(), "at0500");

        // ITEM_LIST: the count, and lookup by runtime name rather than node id.
        let list = ItemList::new(
            attrs("readings", "at0600"),
            vec![
                count_element("systolic", 120),
                count_element("diastolic", 80),
                count_element("pulse", 72),
            ],
        );
        assert_eq!(list.item_count(), 3, "the list reported the wrong size");
        assert_eq!(list.items().len(), list.item_count());
        assert_eq!(
            ItemList::new(attrs("empty", "at0601"), Vec::new()).item_count(),
            0
        );

        // Every item shares `at0001`, so a lookup that matched the node id
        // would return the first regardless — the name is what tells them
        // apart, and a `!=` returns the wrong one rather than none.
        let found = list
            .named_item("diastolic")
            .expect("diastolic is in the list");
        assert_eq!(found.name().value(), "diastolic");
        assert_eq!(
            list.named_item("pulse").map(|e| e.name().value()),
            Some("pulse")
        );
        assert!(list.named_item("nonesuch").is_none());
    }

    /// A `HISTORY` reports its duration and whether its events fall on the
    /// declared period.
    ///
    /// Four mutants, including the guard that refuses a calendar period
    /// (`lib:A-09`). `Some(false)` from `is_period_consistent` is a real
    /// finding — a series declared periodic whose samples are not on the period
    /// will be resampled or graphed wrongly by anything that trusts the
    /// declaration — so the difference between `None` and `Some(false)` is the
    /// whole point of the method.
    #[test]
    fn a_history_reports_its_duration_and_whether_its_period_holds() {
        let event = |offset_minutes: u32| -> Event {
            PointEvent::new(
                attrs("sample", "at0700"),
                DvDateTime::new(&format!("2026-08-03T09:{offset_minutes:02}:00Z")).unwrap(),
                ItemTree::new(attrs("data", "at0701"), Vec::new()).into(),
            )
            .into()
        };
        let history = |events: Vec<Event>| {
            History::new(
                attrs("series", "at0702"),
                DvDateTime::new("2026-08-03T09:00:00Z").unwrap(),
                events,
                None,
            )
            .unwrap()
        };

        // Duration: absent unless recorded.
        let plain = history(vec![event(0)]);
        assert_eq!(plain.duration(), None);
        let timed = history(vec![event(0)])
            .with_duration(crate::rm::data_types::DvDuration::new("PT30M").unwrap());
        assert_eq!(timed.duration().map(|d| d.value().as_str()), Some("PT30M"));

        // Not periodic: the question does not arise.
        assert!(!plain.is_periodic());
        assert_eq!(plain.is_period_consistent(), None);

        // Periodic and consistent: every offset is a multiple of five minutes.
        let consistent = history(vec![event(0), event(5), event(10)])
            .with_period(crate::rm::data_types::DvDuration::new("PT5M").unwrap())
            .unwrap();
        assert!(consistent.is_periodic());
        assert_eq!(consistent.is_period_consistent(), Some(true));

        // Periodic and *not* consistent: one sample is off the grid. This must
        // be `Some(false)`, not `None` — it is an answer, not an absence.
        let inconsistent = history(vec![event(0), event(5), event(7)])
            .with_period(crate::rm::data_types::DvDuration::new("PT5M").unwrap())
            .unwrap();
        assert_eq!(
            inconsistent.is_period_consistent(),
            Some(false),
            "a series off its declared period was reported consistent"
        );

        // A calendar period has no fixed length in seconds, so the modulo is
        // undefined and the answer is refused rather than approximated. Both
        // halves of the guard matter, so months and years are checked apart.
        for calendar in ["P1M", "P1Y"] {
            let h = history(vec![event(0), event(5)])
                .with_period(crate::rm::data_types::DvDuration::new(calendar).unwrap())
                .unwrap();
            assert!(h.is_periodic());
            assert_eq!(
                h.is_period_consistent(),
                None,
                "{calendar} was treated as a fixed number of seconds"
            );
        }

        // RCA-TEST-2: a period beyond `i64` seconds is unknown, not saturated:
        // 2^63 seconds is the first whole-second count that does not fit.
        let beyond = history(vec![event(0), event(5)])
            .with_period(crate::rm::data_types::DvDuration::new("PT9223372036854775808S").unwrap())
            .unwrap();
        assert_eq!(beyond.is_period_consistent(), None);
    }

    /// `R4.12c`, `lib:A-167`: a fraction makes the question unanswerable; it is
    /// not rounded into a verdict. Equal fractions cancel, so `.1` to `.1` is a
    /// whole number of seconds.
    #[test]
    fn a_fractional_offset_or_period_is_not_answerable() {
        let consistent = |origin: &str, at: &str, period: &str| {
            let time = |s: &str| DvDateTime::new(&format!("2026-08-03T09:00:{s}Z")).unwrap();
            let event = PointEvent::new(
                attrs("sample", "at0700"),
                time(at),
                ItemTree::new(attrs("data", "at0701"), Vec::new()).into(),
            );
            History::new(
                attrs("series", "at0702"),
                time(origin),
                vec![event.into()],
                None,
            )
            .unwrap()
            .with_period(crate::rm::data_types::DvDuration::new(period).unwrap())
            .unwrap()
            .is_period_consistent()
        };
        assert_eq!(consistent("00", "02", "PT1.5S"), None);
        assert_eq!(consistent("00", "01.2", "PT2S"), None);
        assert_eq!(consistent("00", "00.5", "PT1S"), None);
        assert_eq!(consistent("00.1", "02.10", "PT2S"), Some(true));
        assert_eq!(consistent("00.1", "03.1", "PT2S"), Some(false));
        assert_eq!(consistent("00", "02.0", "PT2.0S"), Some(true));
    }

    /// `R4.16`, `lib:A-167`: the start is exact to the last digit written, or
    /// refused.
    #[test]
    fn an_interval_start_keeps_fractions_of_a_second() {
        let start = |time: &str, width: &str| {
            IntervalEvent::new(
                attrs("summary", "at0100"),
                DvDateTime::new(time).unwrap(),
                ItemTree::new(attrs("data", "at0101"), Vec::new()).into(),
                crate::rm::data_types::DvDuration::new(width).unwrap(),
                terminology::event_math_function::MEAN,
            )
            .unwrap()
            .interval_start_time()
            .map(|t| t.as_str().to_owned())
        };
        for (time, width, expected) in [
            (
                "2026-08-03T09:00:03.750Z",
                "PT1S",
                "2026-08-03T09:00:02.750Z",
            ),
            ("2026-08-03T09:00:03Z", "PT1.5S", "2026-08-03T09:00:01.5Z"),
            ("2026-08-03T09:00:03Z", "PT0.4S", "2026-08-03T09:00:02.6Z"),
            (
                "2026-08-03T09:00:03,75Z",
                "PT0.7S",
                "2026-08-03T09:00:03.05Z",
            ),
            ("2026-08-03T09:00:03.5Z", "PT0.5S", "2026-08-03T09:00:03.0Z"),
            // The borrow crosses a day.
            (
                "2026-08-03T00:00:00Z",
                "PT0.001S",
                "2026-08-02T23:59:59.999Z",
            ),
        ] {
            assert_eq!(start(time, width).unwrap(), expected, "{time} - {width}");
        }
        // 38 digits can be counted and 40 cannot; neither is shortened.
        let nines = |n: usize| "9".repeat(n);
        assert_eq!(
            start("2026-08-03T09:00:01Z", &format!("PT0.{}S", nines(38))).unwrap(),
            format!("2026-08-03T09:00:00.{}1Z", "0".repeat(37))
        );
        assert!(start("2026-08-03T09:00:01Z", &format!("PT0.{}S", nines(40))).is_err());
    }

    #[test]
    fn interval_start_time_refuses_partial_dates_and_overflowing_widths() {
        use crate::rm::data_types::{DvDateTime, DvDuration};

        let make = |time: &str, width: &str| {
            IntervalEvent::new(
                LocatableAttrs::named("Interval", "at0002").unwrap(),
                DvDateTime::new(time).unwrap(),
                ItemStructure::Single(ItemSingle::new(
                    LocatableAttrs::named("Data", "at0003").unwrap(),
                    Element::new_null(
                        LocatableAttrs::named("Item", "at0004").unwrap(),
                        crate::terminology::null_flavour::UNKNOWN,
                    )
                    .unwrap(),
                )),
                DvDuration::new(width).unwrap(),
                crate::terminology::event_math_function::MEAN,
            )
            .unwrap()
        };

        let partial = make("2026-08", "PT1H");
        assert!(matches!(
            partial.interval_start_time(),
            Err(crate::Error::Unsupported { .. })
        ));

        let overflow = make("2026-08-01T09:00:00Z", "PT9223372036854775808S");
        assert!(matches!(
            overflow.interval_start_time(),
            Err(crate::Error::Unsupported { .. })
        ));

        let elem = Item::Element(
            Element::new_null(
                LocatableAttrs::named("Leaf", "at0004").unwrap(),
                crate::terminology::null_flavour::UNKNOWN,
            )
            .unwrap(),
        );
        assert_eq!(elem.name().value(), "Leaf");
        let row =
            Cluster::new(LocatableAttrs::named("Row", "at0002").unwrap(), vec![elem]).unwrap();
        let table = ItemTable::new(LocatableAttrs::named("Table", "at0001").unwrap(), vec![row]);
        assert_eq!(
            table
                .element_at_cell(0, 0)
                .map(|e| e.locatable.name().value()),
            Some("Leaf")
        );
    }
}
