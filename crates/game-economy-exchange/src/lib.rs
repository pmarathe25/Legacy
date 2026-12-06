//! Individual exchange and requests, reconciled against real lot transfers.
use game_goods_cargo::GoodsCargo;
use game_lot_projection::market;
use game_lot_runtime::Events;
use game_lots::{Transaction, View};
use game_market::{Market, demand::ResaleValue};
pub use game_market_auto::Together;
pub use game_market_proposals::EndpointLookup;
use game_opinions::Opinions;
use game_production_model::{Good, PersonSnapshot};
use rayon::prelude::*;

fn reserve(busy: &mut Vec<u64>, actors: impl IntoIterator<Item = u64>) {
    busy.extend(actors);
    busy.par_sort_unstable();
    busy.dedup();
}
pub struct Context<'a> {
    pub market: Option<&'a Market>,
    pub view: &'a View,
    pub capacity: u64,
    pub cargo: Option<&'a GoodsCargo>,
    pub people: &'a [PersonSnapshot],
    pub goods: &'a [Good],
    pub now: u128,
    pub opinions: Option<&'a Opinions>,
    pub endpoint: Option<&'a game_market_proposals::EndpointLookup<'a>>,
    pub together: Option<&'a game_market_auto::Together<'a>>,
}
impl Context<'_> {
    fn resale_value(&self, market: &Market, person: u64, good: u32) -> u64 {
        let Some(demand) = market.demand.as_deref() else {
            return 0;
        };
        let lifetime = self.goods.binary_search_by_key(&good, |row| row.id).ok()
            .and_then(|index| self.goods[index].food.as_ref()?.shelf_days)
            .map(|days| u128::from(days) * 86_400_000);
        demand.value(person, good, self.now, self.view.footprints.units(good), lifetime)
    }

    pub fn trade(
        &self,
        busy: &mut Vec<u64>,
        action_base: u64,
    ) -> Result<Option<market::Plan>, String> {
        let Some(market) = self.market else {
            return Ok(None);
        };
        let resale = |person, good| self.resale_value(market, person, good);
        let resale = market.demand.is_some().then_some(&resale as &ResaleValue<'_>);
        let plan = market::Context {
            market,
            view: self.view,
            capacity: self.capacity,
            people: self.people,
            goods: self.goods,
            busy,
            opinions: self.opinions,
            together: self.together,
        }
        .plan_with_preferences(
            action_base,
            self.cargo.ok_or("market needs cargo projection")?,
            resale,
        )?;
        reserve(busy, plan.actors());
        Ok(Some(plan))
    }
    pub fn proposals(
        &self,
        busy: &mut Vec<u64>,
    ) -> Result<Option<game_market_proposals::Draft>, String> {
        let Some(market) = self.market else {
            return Ok(None);
        };
        let cargo = self.cargo.ok_or("market needs cargo projection")?;
        let resale = |person, good| self.resale_value(market, person, good);
        let resale = market.demand.is_some().then_some(&resale as &ResaleValue<'_>);
        let plan = game_market_proposals::prepare_with_preferences(
            market,
            cargo,
            self.people,
            busy,
            self.view.boundary,
            self.endpoint,
            resale,
        )?;
        if let Some(plan) = &plan {
            reserve(busy, plan.actors.iter().copied());
        }
        Ok(plan)
    }
}
pub fn actions(plan: Option<&market::Plan>) -> &[Transaction] {
    plan.map_or(&[], market::Plan::actions)
}
pub fn publish(
    trade: Option<&market::Plan>,
    proposals: Option<game_market_proposals::Draft>,
    market: &mut Option<Market>,
    opinions: &mut Option<Opinions>,
    events: &Events,
) -> Result<(), String> {
    if let (Some(plan), Some(market)) = (trade, market.as_mut())
        && let Some(decisions) = plan.decisions(market, events)?
    {
        if let Some(opinions) = opinions {
            opinions.learn_help(decisions.gifts());
        }
        decisions.commit(market);
    }
    if let (Some(proposals), Some(market)) = (proposals, market) {
        proposals.commit(market);
    }
    Ok(())
}
