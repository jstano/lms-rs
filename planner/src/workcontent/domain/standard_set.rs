use ids::StandardSetId;

pub struct StandardSet {
    id: StandardSetId
}

impl StandardSet {
    pub fn new(id: StandardSetId) -> Self {
        Self {
            id
        }
    }

    pub fn id(&self) -> StandardSetId {
        self.id
    }
}
