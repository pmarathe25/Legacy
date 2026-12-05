//! Voluntary breaks retain the job, its site, and its inputs.
use super::*;

impl CoreHost {
    pub fn work_is_voluntarily_paused(&self, job: u64) -> bool {
        self.voluntarily_paused_work.binary_search(&job).is_ok()
    }

    fn unfinished_job(&self, job: u64, worker: u64) -> Option<&game_production::Job> {
        let work = self.core.physical.work();
        let row = &work[work.binary_search_by_key(&job, |row| row.job.id).ok()?];
        (row.phase == game_lot_runtime::Phase::Working
            && row.job.worker == worker
            && row.job.remaining > 0)
            .then_some(&row.job)
    }

    pub(super) fn pause_jobs(&mut self, requests: &[(u64, u64)]) -> Result<(), String> {
        if requests.is_empty() {
            return Ok(());
        }
        let mut jobs: Vec<_> = requests.par_iter().map(|row| row.0).collect();
        jobs.par_sort_unstable();
        if jobs.par_windows(2).any(|pair| pair[0] == pair[1])
            || requests.par_iter().any(|&(job, worker)| {
                self.work_is_voluntarily_paused(job) || self.unfinished_job(job, worker).is_none()
            })
        {
            return Err("only a worker may pause their own unfinished job".into());
        }
        let rates = &self
            .core
            .physical
            .work_interval()
            .ok_or("no physical interval")?
            .rates;
        let mut paused = self.paused_work_rates.clone();
        paused.par_extend(
            rates
                .par_iter()
                .copied()
                .filter(|row| jobs.binary_search(&row.0).is_ok()),
        );
        paused.par_sort_unstable_by_key(|row| row.0);
        self.base_shared_rates(&mut paused);
        if jobs
            .par_iter()
            .any(|job| paused.binary_search_by_key(job, |row| row.0).is_err())
        {
            return Err("cannot pause a job without a work rate".into());
        }
        let active: Vec<_> = rates
            .par_iter()
            .copied()
            .filter(|row| jobs.binary_search(&row.0).is_err())
            .collect();
        self.core.physical.replace_interval_rates(&active)?;
        self.finished_shared_jobs(&jobs, &[]);
        self.paused_work_rates = paused;
        self.voluntarily_paused_work.append(&mut jobs);
        self.voluntarily_paused_work.par_sort_unstable();
        self.work_checked_revision = None;
        Ok(())
    }

    pub(super) fn can_return_to_work(&self, worker: u64, job: u64) -> bool {
        self.work_is_voluntarily_paused(job)
            && self.unfinished_job(job, worker).is_some_and(|job| {
                self.core.person(worker).is_some_and(|person| {
                    person.health > 0
                        && person.region == Some(job.region)
                        && self.regional_stock_reachable(worker, job.region)
                })
            })
    }

    pub(super) fn resume_jobs(&mut self, jobs: &[u64]) {
        if !jobs.is_empty() {
            self.voluntarily_paused_work
                .retain(|job| jobs.binary_search(job).is_err());
            self.work_checked_revision = None;
        }
    }

    pub fn set_controlled_work_paused(
        &mut self,
        person: u64,
        job: u64,
        paused: bool,
    ) -> Result<(), String> {
        if self.controlled_person(person)?.health == 0 {
            return Err("the controlled worker is incapacitated".into());
        }
        if paused {
            return self.pause_jobs(&[(job, person)]);
        }
        if !self.can_return_to_work(person, job)
            || self.choice_busy(&[]).binary_search(&person).is_ok()
            || self.assisting_people().binary_search(&person).is_ok()
            || self
                .decision_occupations(&[])
                .is_some_and(|busy| busy.binary_search(&person).is_ok())
        {
            return Err(
                "returning to work requires an unfinished job and an available worker at its site"
                    .into(),
            );
        }
        self.resume_jobs(&[job]);
        Ok(())
    }
}
