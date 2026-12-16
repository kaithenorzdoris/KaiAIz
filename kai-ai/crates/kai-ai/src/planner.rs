use std::collections::VecDeque;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlanState {
    Draft,
    PendingConfirmation,
    Approved,
    Executing,
    Completed,
    Failed,
}

#[derive(Debug, Clone)]
pub struct Plan {
    pub id: String,
    pub state: PlanState,
    pub steps: VecDeque<String>,
}

#[derive(Debug, Default)]
pub struct Planner {
    plans: std::collections::HashMap<String, Plan>,
}

impl Planner {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn create(&mut self, id: &str, initial_steps: Vec<&str>) -> Plan {
        let plan = Plan {
            id: id.to_string(),
            state: PlanState::Draft,
            steps: initial_steps.into_iter().map(str::to_string).collect(),
        };
        self.plans.insert(id.to_string(), plan.clone());
        plan
    }

    pub fn next_state(&mut self, plan_id: &str, state: PlanState) -> Option<PlanState> {
        let plan = self.plans.get_mut(plan_id)?;
        plan.state = state.clone();
        Some(state)
    }

    pub fn get(&self, plan_id: &str) -> Option<&Plan> {
        self.plans.get(plan_id)
    }
}
