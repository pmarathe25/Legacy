//! Personal itineraries driven by accepted travel, observations, and elapsed time.
use crate::elapsed_invitations::{Invitations, Offer, Response};
use crate::provisions::{ProvisionChoice, SupplyVisit};
use crate::rendezvous::{self, Proposal, Rendezvous, ReturnPreference, RouteGroup};
use crate::{DeliveryAcquisition, DeliveryPreference, Missions, Objective};
use game_economy_person::{Person, travel};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Stage {
    Ready,
    Outbound,
    Visiting { until_millis: u128 },
    ReadyToReturn,
    Returning,
    Completed,
    Abandoned,
    Died,
}

impl Stage {
    pub fn active(self) -> bool {
        !matches!(self, Self::Completed | Self::Abandoned | Self::Died)
    }

    pub fn at_destination(self) -> bool {
        matches!(self, Self::Visiting { .. } | Self::ReadyToReturn)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Itinerary {
    pub id: u64,
    pub person: u64,
    pub origin: u64,
    pub destination: u64,
    pub visit_millis: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub depart_after_millis: Option<u128>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rendezvous: Option<Rendezvous>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) waypoint_wait_until_millis: Option<u128>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub return_rendezvous: Option<ReturnPreference>,
    pub go_on: bool,
    pub head_home: bool,
    pub stage: Stage,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub objective: Option<Objective>,
    #[serde(default)]
    pub objective_met: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delivery_preference: Option<DeliveryPreference>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visited_supply_store: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visited_provision_store: Option<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EventKind {
    Planned,
    DepartureScheduled {
        depart_after_millis: Option<u128>,
    },
    RendezvousChanged {
        rendezvous: Option<Rendezvous>,
    },
    CompanionsDeparted {
        group: u64,
        companions: u64,
    },
    OutboundLeg,
    ReturnLeg,
    RouteUnavailable,
    ReachedDestination,
    VisitElapsed,
    ReturnChosen,
    ReachedOrigin,
    Abandoned,
    Died,
    ObjectiveMet,
    SuppliesAcquired {
        good: u32,
        quantity: u64,
        from: game_lots::Place,
    },
    ProvisionsPacked {
        good: u32,
        quantity: u64,
        from: game_lots::Place,
    },
    Invitation {
        invite: u64,
        recipient: u64,
        response: Option<Response>,
        joined_itinerary: Option<u64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        rendezvous_group: Option<u64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        return_group: Option<u64>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Event {
    pub at_millis: u128,
    pub itinerary: u64,
    pub person: u64,
    pub region: u64,
    pub kind: EventKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub food_observed: Option<u64>,
}

#[derive(Clone, Copy)]
pub struct Plan {
    pub person: u64,
    pub origin: u64,
    pub destination: u64,
    pub visit_millis: u64,
    pub depart_after_millis: Option<u128>,
    pub head_home: bool,
    pub objective: Option<Objective>,
}

#[derive(Clone, Copy)]
pub struct Delivery {
    pub traveler: u64,
    pub receiver: u64,
    pub region: u64,
    pub good: u32,
    pub quantity: u64,
}

#[derive(Clone, Copy)]
pub struct SupplyNeed {
    pub recipient: Option<u64>,
    pub good: u32,
    pub desired: u64,
    pub choice: DeliveryAcquisition,
}

#[derive(Clone, Copy)]
pub struct SupplyAcquisition {
    pub itinerary: u64,
    pub region: u64,
    pub good: u32,
    pub quantity: u64,
    pub from: game_lots::Place,
    pub for_provisions: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Expeditions {
    pub next_id: u64,
    pub itineraries: Vec<Itinerary>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub return_reviews: Vec<crate::outbound_review::ReturnReview>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub waypoint_preferences: Vec<crate::waypoint_review::WaypointPreference>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub provisions: Vec<ProvisionChoice>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub invitation_pressure: Option<u64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pending_events: Vec<Event>,
    #[serde(default, skip_serializing_if = "Invitations::is_pristine")]
    pub invitations: Invitations,
}

pub struct TravelContext<'a> {
    pub people: &'a [Person],
    pub travel: &'a travel::Travel,
    pub busy: &'a [u64],
    pub review: travel::RouteReview,
    pub controlled: Option<u64>,
}

impl Itinerary {
    fn new(id: u64, plan: Plan) -> Self {
        Self {
            id,
            person: plan.person,
            origin: plan.origin,
            destination: plan.destination,
            visit_millis: plan.visit_millis,
            depart_after_millis: plan.depart_after_millis,
            rendezvous: None,
            waypoint_wait_until_millis: None,
            return_rendezvous: None,
            go_on: true,
            head_home: plan.head_home,
            stage: Stage::Ready,
            objective: plan.objective,
            objective_met: false,
            delivery_preference: None,
            visited_supply_store: None,
            visited_provision_store: None,
        }
    }

    pub fn supply_need(&self) -> Option<SupplyNeed> {
        if !self.go_on
            || !matches!(
                self.stage,
                Stage::Ready | Stage::Outbound | Stage::Visiting { .. } | Stage::ReadyToReturn
            )
        {
            return None;
        }
        let preference = self.delivery_preference?;
        let choice = preference.acquisition?;
        let Objective::Deliver {
            person,
            good,
            quantity,
            delivered,
        } = self.objective?
        else {
            return None;
        };
        Some(SupplyNeed {
            recipient: Some(person),
            good,
            desired: if self.objective_met {
                0
            } else {
                quantity
                    .saturating_sub(delivered)
                    .saturating_add(preference.reserve)
            },
            choice,
        })
    }

    fn event(&self, at_millis: u128, region: u64, kind: EventKind) -> Event {
        Event {
            at_millis,
            itinerary: self.id,
            person: self.person,
            region,
            kind,
            food_observed: None,
        }
    }

    fn route_target(&self) -> Option<u64> {
        match self.stage {
            Stage::Ready | Stage::Outbound if self.go_on => Some(self.destination),
            Stage::ReadyToReturn | Stage::Returning if self.head_home => Some(self.origin),
            _ => None,
        }
    }
}

impl Expeditions {
    pub fn from_fresh(owner: Missions, unit_millis: u64) -> Result<Self, String> {
        if !owner.events.is_empty() {
            return Err("fresh expeditions cannot contain past events".into());
        }
        let mut itineraries: Vec<_> = owner
            .entries
            .into_par_iter()
            .map(|row| {
                if row.phase != crate::MissionPhase::Ready
                    || row.objective_met
                    || row.party.is_some()
                {
                    return Err("fresh expedition requires an individual plan before departure");
                }
                let visit_millis = row
                    .visit_ticks
                    .checked_mul(unit_millis)
                    .ok_or("visit duration overflow")?;
                Ok(Itinerary {
                    id: row.id,
                    person: row.person,
                    origin: row.origin,
                    destination: row.destination,
                    visit_millis,
                    depart_after_millis: None,
                    rendezvous: None,
                    waypoint_wait_until_millis: None,
                    return_rendezvous: None,
                    go_on: true,
                    head_home: true,
                    stage: Stage::Ready,
                    objective: row.objective,
                    objective_met: false,
                    delivery_preference: row.delivery_preference,
                    visited_supply_store: None,
                    visited_provision_store: None,
                })
            })
            .collect::<Result<_, _>>()?;
        itineraries.par_sort_unstable_by_key(|row| row.id);
        Ok(Self {
            next_id: owner.next_id,
            itineraries,
            return_reviews: Vec::new(),
            waypoint_preferences: Vec::new(),
            provisions: Vec::new(),
            invitation_pressure: owner.pressure_threshold,
            pending_events: Vec::new(),
            invitations: Invitations::default(),
        })
    }

    pub fn validate(
        &self,
        people: &HashSet<u64>,
        regions: &HashSet<u64>,
        goods: &HashSet<u32>,
        now: u128,
    ) -> Result<(), String> {
        self.invitations.validate(people, regions, now)?;
        let mut active: Vec<_> = self
            .itineraries
            .par_iter()
            .filter(|row| row.stage.active())
            .map(|row| row.person)
            .collect();
        active.par_sort_unstable();
        if self.next_id == 0
            || self.invitation_pressure == Some(0)
            || !self.valid_waypoint_preferences(people, regions)
            || self.return_reviews.par_windows(2).any(|rows| rows[0].person >= rows[1].person)
            || self.return_reviews.par_iter().any(|row| !people.contains(&row.person))
            || self.provisions.par_windows(2).any(|rows| rows[0].person >= rows[1].person)
            || self.provisions.par_iter().any(|row| {
                !people.contains(&row.person) || !goods.contains(&row.good) || row.known_store == Some(0)
            })
            || self.pending_events.par_iter().any(|event| {
                event.at_millis > now || self.itineraries.binary_search_by_key(&event.itinerary, |row| row.id)
                    .ok().is_none_or(|index| self.itineraries[index].person != event.person)
            })
            || active.par_windows(2).any(|rows| rows[0] == rows[1])
            || self.itineraries.par_windows(2).any(|rows| rows[0].id >= rows[1].id)
            || self.itineraries.par_iter().any(|row| {
                row.id == 0
                    || row.id >= self.next_id
                    || !people.contains(&row.person)
                    || row.visit_millis == 0
                    || row.origin == row.destination
                    || !regions.contains(&row.origin)
                    || !regions.contains(&row.destination)
                    || row.rendezvous.is_some_and(|plan| plan.group == 0 || !row.stage.active())
                    || row.waypoint_wait_until_millis.is_some_and(|deadline| {
                        !matches!(row.stage, Stage::Outbound | Stage::Returning)
                            || row.rendezvous.is_some_and(|plan| plan.wait_until_millis != deadline)
                    })
                    || row.return_rendezvous.is_some_and(|plan| plan.group == 0)
                    || row.delivery_preference.is_some_and(|preference| {
                        !matches!(row.objective, Some(Objective::Deliver { .. }))
                            || preference.pressure_threshold == Some(0)
                            || preference.acquisition.is_some_and(|choice| choice.pressure_threshold == Some(0))
                    })
                    || row.visited_supply_store.is_some_and(|id| id == 0 || row.delivery_preference.and_then(|preference| preference.acquisition).and_then(|choice| choice.known_store) != Some(id))
                    || row.visited_provision_store.is_some_and(|id| {
                        self.provisions.binary_search_by_key(&row.person, |choice| choice.person)
                            .ok().and_then(|index| self.provisions[index].known_store) != Some(id)
                    })
                    || matches!(row.stage, Stage::Visiting { until_millis } if until_millis < now || until_millis - now > u128::from(row.visit_millis))
                    || match row.objective {
                        None => row.objective_met,
                        Some(Objective::ObserveFood) => false,
                        Some(Objective::Meet { person }) => person == row.person || !people.contains(&person),
                        Some(Objective::Deliver { person, good, quantity, delivered }) => {
                            person == row.person || !people.contains(&person) || !goods.contains(&good)
                                || quantity == 0 || delivered > quantity || (delivered == quantity) != row.objective_met
                        }
                    }
            })
        {
            return Err("invalid elapsed expeditions".into());
        }
        Ok(())
    }

    pub fn supply_options(&self, row: &Itinerary) -> impl Iterator<Item = SupplyNeed> {
        let wanted = (row.stage.active() && (row.go_on || row.head_home)).then(|| {
            self.provisions.binary_search_by_key(&row.person, |choice| choice.person)
                .ok().map(|index| self.provisions[index].supply_need())
        }).flatten();
        row.supply_need().into_iter().chain(wanted)
    }

    pub fn active(&self, person: u64) -> Option<&Itinerary> {
        self.itineraries
            .iter()
            .find(|row| row.person == person && row.stage.active())
    }

    pub fn start(&mut self, plan: Plan, now: u128) -> Result<Event, String> {
        if plan.origin == plan.destination
            || plan.visit_millis == 0
            || self.active(plan.person).is_some()
        {
            return Err("an expedition requires a different destination, a positive visit, and an available itinerary".into());
        }
        let id = self.next_id;
        self.next_id = id.checked_add(1).ok_or("expedition ID overflow")?;
        let itinerary = Itinerary::new(id, plan);
        let event = itinerary.event(now, plan.origin, EventKind::Planned);
        self.itineraries.push(itinerary);
        Ok(event)
    }

    /// Publish disjoint responses to offers selected from the same opening frame.
    pub fn offer_separate_trips(
        &mut self,
        offers: &[(Offer, Option<(Response, bool)>)],
        now: u128,
    ) -> Result<Vec<Event>, String> {
        if offers.is_empty() {
            return Ok(Vec::new());
        }
        let invitations = self.invitations.prepare_offers(offers, now)?;
        let senders: HashSet<_> = offers.par_iter().map(|row| row.0.inviter).collect();
        let recipients: HashSet<_> = offers.par_iter().map(|row| row.0.recipient).collect();
        let active: HashSet<_> = self
            .itineraries
            .par_iter()
            .filter(|row| row.stage.active())
            .map(|row| row.person)
            .collect();
        if senders.len() != offers.len() || recipients.len() != offers.len() {
            return Err(
                "expedition offers in the frame must have disjoint senders and recipients".into(),
            );
        }
        let mut next_id = self.next_id;
        let join_ids: Vec<_> = offers
            .iter()
            .map(|(_, reply)| {
                if matches!(
                    reply,
                    Some((Response::Joined | Response::JoinedUnderPressure, _))
                ) {
                    let id = next_id;
                    next_id = next_id.checked_add(1).ok_or("expedition ID overflow")?;
                    Ok(Some(id))
                } else {
                    Ok(None)
                }
            })
            .collect::<Result<_, &str>>()?;
        let prepared: Vec<_> = invitations
            .par_iter()
            .zip(offers)
            .zip(join_ids)
            .map(|((invitation, (_, reply)), joined_itinerary)| {
                let source = &self.itineraries[self
                    .itineraries
                    .binary_search_by_key(&invitation.itinerary, |row| row.id)
                    .map_err(|_| "unknown inviting itinerary")?];
                if source.person != invitation.inviter
                    || source.stage != Stage::Ready
                    || source.origin != invitation.origin
                    || source.destination != invitation.destination
                    || source.visit_millis != invitation.visit_millis
                    || source.depart_after_millis != invitation.depart_after_millis
                    || source.rendezvous.map(|row| row.group) != invitation.rendezvous_group
                {
                    return Err("expedition invitation differs from the sender's itinerary".into());
                }
                let joined = match (joined_itinerary, reply) {
                    (Some(id), Some((_, head_home))) => {
                        if active.contains(&invitation.recipient) {
                            return Err(
                                "expedition recipient already has an active itinerary".into()
                            );
                        }
                        let mut row = Itinerary::new(
                            id,
                            invitation.personal_plan(invitation.origin, *head_home),
                        );
                        if let Some(choice) = self.invitations.preference(invitation.recipient, invitation.destination) {
                            row.rendezvous = invitation.personal_rendezvous(choice, now);
                            if *head_home {
                                row.return_rendezvous = invitation.personal_return(choice);
                            }
                        }
                        Some(row)
                    }
                    (_, Some((Response::Withdrawn, _))) => {
                        return Err(
                            "an opening invitation cannot be withdrawn by a recipient".into()
                        );
                    }
                    _ => None,
                };
                let note = source.event(
                    now,
                    invitation.origin,
                    EventKind::Invitation {
                        invite: invitation.id,
                        recipient: invitation.recipient,
                        response: reply.map(|row| row.0),
                        joined_itinerary,
                        rendezvous_group: invitation.rendezvous_group,
                        return_group: invitation.return_group,
                    },
                );
                Ok((note, joined, reply.is_none().then_some(*invitation)))
            })
            .collect::<Result<_, String>>()?;
        let mut events = Vec::with_capacity(offers.len());
        let mut pending = Vec::new();
        for (note, joined, notification) in prepared {
            events.push(note);
            if let Some(row) = joined {
                events.push(row.event(now, row.origin, EventKind::Planned));
                if row.rendezvous.is_some() {
                    events.push(row.event(now, row.origin, EventKind::RendezvousChanged { rendezvous: row.rendezvous }));
                }
                self.itineraries.push(row);
            }
            pending.extend(notification);
        }
        self.next_id = next_id;
        self.invitations.commit_offers(&invitations, &pending);
        Ok(events)
    }

    pub fn record_supply_store_attempts(&mut self, attempts: &mut [SupplyVisit]) {
        let record = |row: &mut Itinerary, visit: SupplyVisit| {
            let visited = if visit.for_provisions {
                &mut row.visited_provision_store
            } else {
                &mut row.visited_supply_store
            };
            *visited = Some(visit.store);
        };
        if attempts.len() <= 64 {
            for &visit in attempts.iter() {
                if let Ok(index) = self.itineraries.binary_search_by_key(&visit.itinerary, |row| row.id) {
                    record(&mut self.itineraries[index], visit);
                }
            }
        } else {
            attempts.par_sort_unstable_by_key(|visit| visit.itinerary);
            self.itineraries.par_iter_mut().for_each(|row| {
                if let Ok(index) = attempts.binary_search_by_key(&row.id, |visit| visit.itinerary) {
                    record(row, attempts[index]);
                }
            });
        }
    }

    pub fn supply_events(&self, receipts: &[SupplyAcquisition], now: u128) -> Vec<Event> {
        receipts
            .par_iter()
            .filter_map(|row| {
                let index = self
                    .itineraries
                    .binary_search_by_key(&row.itinerary, |itinerary| itinerary.id)
                    .ok()?;
                Some(self.itineraries[index].event(
                    now,
                    row.region,
                    if row.for_provisions {
                        EventKind::ProvisionsPacked {
                            good: row.good,
                            quantity: row.quantity,
                            from: row.from,
                        }
                    } else {
                        EventKind::SuppliesAcquired {
                            good: row.good,
                            quantity: row.quantity,
                            from: row.from,
                        }
                    },
                ))
            })
            .collect()
    }

    pub fn abandon(&mut self, person: u64, region: u64, now: u128) -> Result<Event, String> {
        let row = self
            .itineraries
            .iter_mut()
            .find(|row| row.person == person && row.stage.active())
            .ok_or("no active itinerary")?;
        row.stage = Stage::Abandoned;
        row.rendezvous = None;
        row.waypoint_wait_until_millis = None;
        Ok(row.event(now, region, EventKind::Abandoned))
    }

    pub fn choose_return(&mut self, person: u64) -> Result<(), String> {
        let row = self
            .itineraries
            .iter_mut()
            .find(|row| row.person == person && row.stage.active())
            .ok_or("no active itinerary")?;
        match row.stage {
            Stage::Outbound => row.turn_back(),
            Stage::Visiting { .. } | Stage::ReadyToReturn => row.stage = Stage::ReadyToReturn,
            Stage::Returning => {}
            _ => return Err("return requires an expedition already underway".into()),
        }
        row.head_home = true;
        Ok(())
    }

    pub fn next_visit_deadline(&self) -> Option<u128> {
        self.itineraries
            .par_iter()
            .filter_map(|row| match row.stage {
                Stage::Visiting { until_millis } => Some(until_millis),
                _ => None,
            })
            .min()
    }

    pub fn visit_deadlines(&mut self, now: u128) -> Vec<Event> {
        self.itineraries
            .par_iter_mut()
            .flat_map_iter(|row| {
                if !matches!(row.stage, Stage::Visiting { until_millis } if now >= until_millis) {
                    return [None, None].into_iter().flatten();
                }
                row.stage = Stage::ReadyToReturn;
                let mut appointment = None;
                if row.head_home && row.rendezvous.is_none()
                    && let Some(choice) = row.return_rendezvous
                {
                    row.rendezvous = Some(choice.at(now));
                    appointment = Some(row.event(now, row.destination, EventKind::RendezvousChanged { rendezvous: row.rendezvous }));
                }
                [Some(row.event(now, row.destination, EventKind::VisitElapsed)), appointment].into_iter().flatten()
            })
            .collect()
    }

    /// A participant can revise their own appointment until they depart.
    pub fn schedule_departure(
        &mut self,
        person: u64,
        depart_after_millis: Option<u128>,
        now: u128,
    ) -> Result<Event, String> {
        let row = self
            .itineraries
            .iter_mut()
            .find(|row| row.person == person && row.stage == Stage::Ready)
            .ok_or("the traveler has no itinerary awaiting departure")?;
        row.depart_after_millis = depart_after_millis;
        Ok(row.event(
            now,
            row.origin,
            EventKind::DepartureScheduled {
                depart_after_millis,
            },
        ))
    }

    /// One route proposal per actor. In worlds with personal routing, use only
    /// the actor's reports. Reports may be wrong when physical travel is tried.
    pub fn departures(&self, context: TravelContext<'_>) -> Vec<Proposal> {
        let TravelContext {
            people,
            travel,
            busy,
            review,
            controlled,
        } = context;
        let now = review.elapsed.map_or(u128::from(review.tick), |(now, _)| now);
        let mut targets: Vec<_> = self
            .itineraries
            .par_iter()
            .filter_map(Itinerary::route_target)
            .collect();
        if targets.is_empty() {
            return Vec::new();
        }
        targets.par_sort_unstable();
        targets.dedup();
        let familiar = (!travel.personal_routing).then(|| travel::routes(travel, &targets));
        let mut reports: Vec<_> = if travel.personal_routing {
            travel.observations.par_iter().collect()
        } else {
            Vec::new()
        };
        reports.par_sort_unstable_by_key(|row| row.person);
        let proposals = self
            .itineraries
            .par_iter()
            .filter_map(|row| {
                let target = row.route_target()?;
                if row.stage == Stage::Ready
                    && row.depart_after_millis.is_some_and(|due| now < due)
                {
                    return None;
                }
                if controlled.is_some_and(|actor| actor != row.person)
                    || busy.binary_search(&row.person).is_ok()
                {
                    return None;
                }
                let person = &people[people
                    .binary_search_by_key(&row.person, |person| person.id)
                    .ok()?];
                let source = person.region?;
                let rendezvous = row.rendezvous.filter(|_| controlled.is_none());
                if person.health == 0
                    || (person.controlled && controlled.is_none() && rendezvous.is_none())
                    || source == target
                {
                    return None;
                }
                let first_leg = if let Some(routes) = &familiar {
                    routes.get(&(source, target))?.1
                } else {
                    let a = reports.partition_point(|report| report.person < row.person);
                    let b = reports.partition_point(|report| report.person <= row.person);
                    let paths = travel::known_paths_at(&reports[a..b], source, review);
                    paths.get(&target)?.1
                };
                Some(Proposal {
                    departure: travel::Departure { person: row.person, destination: first_leg },
                    group: rendezvous.map(|plan| RouteGroup {
                        group: plan.group, source, first_leg, destination: target,
                    }),
                    minimum_companions: rendezvous.filter(|plan| now < plan.wait_until_millis)
                        .map_or(0, |plan| plan.minimum_companions),
                })
            })
            .collect();
        rendezvous::admit(proposals)
    }

    pub fn set_rendezvous(
        &mut self,
        person: u64,
        choice: Option<Rendezvous>,
        now: u128,
    ) -> Result<Event, String> {
        if choice.is_some_and(|plan| plan.group == 0) {
            return Err("a rendezvous requires a positive group identifier".into());
        }
        let row = self.itineraries.iter_mut()
            .find(|row| row.person == person && row.stage.active())
            .ok_or("the traveler has no active itinerary")?;
        row.rendezvous = choice;
        row.waypoint_wait_until_millis = None;
        let region = if row.stage.at_destination() { row.destination } else { row.origin };
        Ok(row.event(now, region, EventKind::RendezvousChanged { rendezvous: choice }))
    }

    pub fn set_return_rendezvous(&mut self, person: u64, preference: ReturnPreference) -> Result<(), String> {
        if preference.group == 0 {
            return Err("a return rendezvous requires a positive group identifier".into());
        }
        let row = self.itineraries.iter_mut()
            .find(|row| row.person == person && row.stage.active())
            .ok_or("the traveler has no active itinerary")?;
        row.return_rendezvous = Some(preference);
        Ok(())
    }

    pub fn record_departures(
        &mut self,
        proposals: &[Proposal],
        outcomes: &[travel::DepartureOutcome],
        now: u128,
    ) -> Vec<Event> {
        let companions = rendezvous::companions(proposals, outcomes);
        self.itineraries
            .par_iter_mut()
            .filter_map(|row| {
                row.route_target()?;
                let request = proposals.get(
                    proposals
                        .binary_search_by_key(&row.person, |request| request.departure.person)
                        .ok()?,
                )?.departure;
                let accepted = outcomes[outcomes
                    .binary_search_by_key(&row.person, |outcome| outcome.person)
                    .ok()?]
                .departed;
                let kind = if !accepted {
                    EventKind::RouteUnavailable
                } else if matches!(row.stage, Stage::Ready | Stage::Outbound) {
                    row.stage = Stage::Outbound;
                    row.rendezvous = None;
                    row.waypoint_wait_until_millis = None;
                    EventKind::OutboundLeg
                } else {
                    row.stage = Stage::Returning;
                    row.rendezvous = None;
                    row.waypoint_wait_until_millis = None;
                    EventKind::ReturnLeg
                };
                let companion_event = companions.binary_search_by_key(&row.person, |row| row.0)
                    .ok().map(|index| {
                        let (_, group, companions) = companions[index];
                        row.event(now, request.destination, EventKind::CompanionsDeparted { group, companions })
                    });
                Some([Some(row.event(now, request.destination, kind)), companion_event])
            })
            .flat_map_iter(|events| events.into_iter().flatten())
            .collect()
    }

    pub fn locations(&mut self, people: &[Person], now: u128) -> Vec<Event> {
        self.itineraries
            .par_iter_mut()
            .filter_map(|row| {
                if !row.stage.active() {
                    return None;
                }
                let person = &people[people
                    .binary_search_by_key(&row.person, |person| person.id)
                    .ok()?];
                if person.health == 0 && person.immortal.is_none() {
                    row.stage = Stage::Died;
                    row.rendezvous = None;
                    row.waypoint_wait_until_millis = None;
                    return Some(row.event(now, person.region.unwrap_or(0), EventKind::Died));
                }
                let region = person.region?;
                let kind = match row.stage {
                    Stage::Ready | Stage::Outbound if region == row.destination => {
                        row.rendezvous = None;
                        row.waypoint_wait_until_millis = None;
                        row.stage = Stage::Visiting {
                            until_millis: now.saturating_add(u128::from(row.visit_millis)),
                        };
                        EventKind::ReachedDestination
                    }
                    Stage::ReadyToReturn | Stage::Returning if region == row.origin => {
                        row.stage = Stage::Completed;
                        row.rendezvous = None;
                        row.waypoint_wait_until_millis = None;
                        EventKind::ReachedOrigin
                    }
                    _ => return None,
                };
                Some(row.event(now, region, kind))
            })
            .collect()
    }

    /// Completion requires the traveler's own current observation.
    pub fn observed_food(&mut self, observations: &[(u64, u64, u64)], now: u128) -> Vec<Event> {
        self.itineraries
            .par_iter_mut()
            .filter_map(|row| {
                if row.objective_met
                    || !row.stage.at_destination()
                    || row.objective != Some(Objective::ObserveFood)
                {
                    return None;
                }
                let index = observations
                    .binary_search_by_key(&(row.person, row.destination), |&(person, region, _)| {
                        (person, region)
                    })
                    .ok()?;
                row.objective_met = true;
                let mut event = row.event(now, row.destination, EventKind::ObjectiveMet);
                event.food_observed = Some(observations[index].2);
                Some(event)
            })
            .collect()
    }

    pub fn met_people(&mut self, contacts: &[(u64, u64, u64)], now: u128) -> Vec<Event> {
        self.itineraries
            .par_iter_mut()
            .filter_map(|row| {
                let Some(Objective::Meet { person }) = row.objective else {
                    return None;
                };
                if row.objective_met
                    || !row.stage.at_destination()
                    || contacts
                        .binary_search(&(row.person, person, row.destination))
                        .is_err()
                {
                    return None;
                }
                row.objective_met = true;
                Some(row.event(now, row.destination, EventKind::ObjectiveMet))
            })
            .collect()
    }

    pub fn deliveries(&mut self, accepted: &[Delivery], now: u128) -> Vec<Event> {
        self.itineraries
            .par_iter_mut()
            .filter_map(|row| {
                let Some(Objective::Deliver {
                    person,
                    good,
                    quantity,
                    delivered,
                }) = row.objective
                else {
                    return None;
                };
                if row.objective_met || !row.stage.at_destination() {
                    return None;
                }
                let start = accepted.partition_point(|receipt| receipt.traveler < row.person);
                let end = accepted.partition_point(|receipt| receipt.traveler <= row.person);
                let received = accepted[start..end]
                    .iter()
                    .filter(|receipt| {
                        receipt.receiver == person
                            && receipt.region == row.destination
                            && receipt.good == good
                    })
                    .map(|receipt| receipt.quantity)
                    .fold(delivered, u64::saturating_add)
                    .min(quantity);
                if received == delivered {
                    return None;
                }
                row.objective = Some(Objective::Deliver {
                    person,
                    good,
                    quantity,
                    delivered: received,
                });
                row.objective_met = received == quantity;
                row.objective_met
                    .then(|| row.event(now, row.destination, EventKind::ObjectiveMet))
            })
            .collect()
    }
}
