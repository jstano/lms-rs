use crate::id_type;
use crate::workcontent::domain::property::PropertyId;

id_type!(BusinessDriverId, uuid_v4);

pub struct BusinessDriver {
    id: BusinessDriverId,
    property_id: PropertyId,
}

impl BusinessDriver {
    pub fn new(id: BusinessDriverId, property_id: PropertyId) -> Self {
        Self {
            id,
            property_id
        }
    }

    pub fn id(&self) -> BusinessDriverId {
        self.id
    }

    pub fn property_id(&self) -> PropertyId {
        self.property_id
    }
}
