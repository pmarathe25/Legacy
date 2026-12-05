# Individual construction

Owns data-defined kit-to-site blueprints and personal construction choices. A person can assemble a local site only through an accepted physical kit consumption; fear or felt obligation can motivate an otherwise unwilling builder. Construction neither creates an organization nor compels anyone's participation.

An optional `salvage` quantity on a blueprint retains that many actual kit items in site custody instead of consuming them. Their expiry remains unchanged. After successful demolition, the surviving contents become local debris and can be recovered by a controlled character or by independently willing or pressured people. Recovery uses ordinary capacity-limited physical transfers. The same custody commit retires emptied debris.

Optional maintenance rules track wear from completed work by site kind. A site at its wear limit cannot accept new jobs, though already admitted work can finish. A person may repair an idle local site using real carried material; personal willingness, pressure and claims affect autonomous repair choices. A selected repair reserves the site against new work and demolition for the boundary. Only an accepted material transaction resets wear. Construction enrolls new sites and demolition removes their condition record without erasing retained salvage.

The interval host supports authored demolition, salvage, and goal builders. A
goal builder can choose to assemble a site when their own current recipe needs
one and the kit is reachable. Personal preferences can rank that opportunity
against other actions. Demolishing a barrier frees the people it held.
The interval player can inspect local sites and debris and use `build BLUEPRINT`,
`demolish SITE`, and `salvage SITE GOOD QUANTITY`.

A blueprint with an `assembly_millis` duration uses an unfinished project.
People can propose the location, deposit carried kit material, and begin or
stop their labor independently. Work counts down in elapsed milliseconds.
Another worker can take up the remaining effort. A working site and its
maintenance, storage, and access rules appear after successful completion.
Clearing the unfinished site leaves deposited materials available for salvage.

Each optional `construction.project_initiatives` row gives one person their
own interest in proposing, donating, or working. The person's optional
`min_affinity` applies to another person's project. `max_hunger` expresses
their own cutoff for considering the activity. Direct player actions use
`project propose BLUEPRINT`, `project add SITE QUANTITY`, `project work SITE`,
`project stop`, `project inspect SITE`, and `project abandon SITE`.
