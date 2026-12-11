# Personal expeditions over dated custody

A traveler with a personal knowledge mind can set an objective to observe food at the destination. It is completed only after their own fresh local observation, not by an earlier report, another person's observation, or merely departing. The remembered observation can later be communicated under the traveler's own reporting choice.

Stages individual expeditions against real routes, local availability and the economic world's travel state. Departures preserve actual personal goods and never move someone whose physical circumstances no longer permit the trip. A meeting goal requires a real local encounter. An invited companion may participate voluntarily or respond to directed fear or obligation; they reassess that choice during the journey and can stop participating. Cancellation leaves any ongoing physical journey intact. Expedition routes currently require durations representable as `u32` ticks.

A traveler may deliberately seek the person named by their meeting objective at the destination, either willingly or because of their own fear or felt obligation. The other person independently responds according to their own willingness or directed fear or felt obligation. Both can act under pressure. Competing meeting attempts reserve each participant at most once; a refusal does not complete the objective.

A delivery objective tracks actual accepted gifts and independently fulfilled promise transfers from the traveler to a specified person at the destination. Partial deliveries accumulate across boundaries and saves; wrong recipients, failed transfers, taking, unfulfilled promises, and transfers elsewhere do not count. The traveler still decides whether to deliver, and can be motivated by their own fear or felt obligation.

A personal activity preference for expedition delivery (`domain = 46`)
lets a courier weigh a reachable transfer against other local choices.
The courier can do something else and attempt delivery later. The itinerary
credits the objective only after the recipient physically receives the cargo. Completing an objective does not guarantee that the recipient retains the goods.

An optional per-expedition `delivery_preference` enables an autonomous traveler to give toward their own objective after reaching the destination. `willing`, `reserve`, and an optional `pressure_threshold` are individual settings that can be changed during the journey. The traveler retains the configured reserve, and fear or felt obligation toward the recipient can motivate an unwilling person. A missing preference creates no automatic delivery.

The preference may contain an independent `acquisition` choice. A willing or personally pressured traveler can take missing goods from observed regional stock or a named local store into their own custody before continuing the journey, subject to capacity and physical arbitration. `disregard_claims` lets them choose to overlook competing regional stock claims; otherwise their ordinary claim preference applies. Named stores have separate custody. A failed or disabled acquisition does not create goods or bind the traveler to try again.

When walking is enabled, an acquisition may specify `known_store` as a personally known local destination. Before or during a visit, the traveler can walk there when missing supplies are unavailable at their current location, without seeing the store's contents beforehand. Pickup and a possible return to the regional meeting point take additional boundaries. The visit clock continues during local travel; an ongoing leg can finish if the visit ends, and a traveler who still wants the delivery can choose to head back to the regional exit. An empty store does not itself force a return. The preference can be changed during travel.

Set `LEGACY_MISSION_SEARCH=1` on the existing concentrated expedition-acquisition benchmark to measure departures toward a known store. On a Ryzen 5 7600, 100,000 travelers took 70.5 ms with one worker and 24.2 ms with six; state fingerprints matched. These results are specific to the workload and sublinear.

Set `LEGACY_MISSION_AT_DESTINATION=1` instead to measure searches during a visit. On the same machine, 100,000 travelers took 72.4 and 28.5 ms with one and six workers, with matching fingerprints.

## Interval host

Fresh individual plans in `[missions]` are available in the interval host.
The importer converts an authored visit duration to elapsed milliseconds. A
physical arrival starts the visit, and the visit deadline makes a return an
available choice. The itinerary observes each actual leg and leaves a journey
in progress when its traveler abandons the plan. Personal-routing scenarios
use the traveler's own dated route reports when choosing a leg.

The interval player supports `trip REGION VISIT_MILLISECONDS [food]` and
`trip go|survey|back|cancel`. An expedition food survey reads reachable stock.
Meeting objectives use accepted encounters, and delivery objectives count
accepted transfers to the specified recipient in the destination. Independent
delivery preferences can account for carried reserves, felt obligation, or
fear. Visit deadlines and objective receipts are available in history.

Players can use `trip invite PERSON`, `trip invites`, `trip reply ID yes|no`,
and `trip withdraw ID`. An autonomous recipient evaluates the destination
using their own `expedition_invitation_preferences` or responds to directed
fear and obligation if the scenario configures an invitation pressure
threshold. A response creates an independent trip for the recipient. The
recipient may have their own return preference and can abandon the trip.
Travelers can set their own rendezvous, minimum number of companions, and
maximum wait. Those with matching routes and compatible choices can leave
together. A traveler can decline, leave separately, turn back, or continue
when another person stops. No shared roster grants control of a traveler.

An individual can use `[[expedition_waypoint_preferences]]` to consider
waiting for company at an intermediate waypoint. Compare `wait_value` with
`continue_value`. Signed weights on hunger and fatigue change the value of
waiting. The preference names an appointment, the minimum number of companions,
and how long the person is willing to wait. People can withdraw or rejoin
before their waiting time ends. Once they leave, the next waypoint is a new choice. History
records an appointment when it changes and companions when their joint leg
actually departs.

With `[[expedition_invitation_initiatives]]`, a person with a ready itinerary
can choose to invite a reachable companion from a short list of known people.
The sender compares each choice with their own value for leaving without an
invitation. When several offers reach someone at the same time, the receiver's
willingness, felt pressure, and directed affinity determine which reply is
considered. An accepted offer creates the recipient's own itinerary. An offer
to a controlled person stays in their inbox. Expedition history records the
offer and any immediate reply.

An individual delivery plan can include a goal to collect the missing cargo
from reachable regional stock or from a personally known store. The traveler
chooses whether to pursue the detour. Local arrival and physical transfer are
separate events, and other commitments or missing stock can interrupt them.
The same store is tried once per itinerary. Delivery counts only actual
transfers, and the traveler can still choose to leave with incomplete cargo.

`[[expedition_provisions]]` lets individual travelers choose an edible good and
a preferred quantity to carry. They can replenish from reachable regional
stock or walk to a known store. Delivery supplies and personal rations are
recorded separately. People who have food can choose to eat it during the
journey. Shared stock can run out, and a person can depart with an empty pack.
