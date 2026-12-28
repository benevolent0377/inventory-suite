//! Shared copies of master files for lookups and PgUp/PgDn browsing.
//! Refreshed from the server whenever a screen opens or after a save, so
//! changes made from the web app show up here too.
use inv_api::model::{Product, Vendor};
use inv_core::{ProductId, VendorId};

#[derive(Debug, Clone, Default)]
pub struct Cache {
    products: Vec<Product>,
    vendors: Vec<Vendor>,
    pub products_loaded: bool,
    pub vendors_loaded: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Nav {
    First,
    Prev,
    Next,
    Last,
}

impl Cache {
    pub fn products(&self) -> &[Product] {
        &self.products
    }

    pub fn vendors(&self) -> &[Vendor] {
        &self.vendors
    }

    pub fn set_products(&mut self, mut products: Vec<Product>) {
        products.sort_by(|a, b| a.sku.cmp(&b.sku));
        self.products = products;
        self.products_loaded = true;
    }

    pub fn set_vendors(&mut self, mut vendors: Vec<Vendor>) {
        vendors.sort_by_key(|v| v.id);
        self.vendors = vendors;
        self.vendors_loaded = true;
    }

    /// Exact match first, then case-insensitive.
    pub fn product_by_sku(&self, sku: &str) -> Option<&Product> {
        let sku = sku.trim();
        self.products
            .iter()
            .find(|p| p.sku.as_str() == sku)
            .or_else(|| {
                self.products
                    .iter()
                    .find(|p| p.sku.as_str().eq_ignore_ascii_case(sku))
            })
    }

    pub fn product(&self, id: ProductId) -> Option<&Product> {
        self.products.iter().find(|p| p.id == id)
    }

    pub fn vendor(&self, id: VendorId) -> Option<&Vendor> {
        self.vendors.iter().find(|v| v.id == id)
    }

    pub fn vendor_name(&self, id: Option<VendorId>) -> &str {
        id.and_then(|id| self.vendor(id))
            .map_or("", |v| v.name.as_str())
    }

    /// Browse products in item-number order relative to `current`.
    pub fn product_nav(&self, current: Option<&str>, nav: Nav) -> Option<&Product> {
        browse(&self.products, current.map(str::trim), nav, |p| {
            p.sku.as_str()
        })
    }

    pub fn vendor_nav(&self, current: Option<VendorId>, nav: Nav) -> Option<&Vendor> {
        browse(&self.vendors, current, nav, |v| v.id)
    }

    pub fn upsert_product(&mut self, product: Product) {
        self.products.retain(|p| p.id != product.id);
        self.products.push(product);
        self.products.sort_by(|a, b| a.sku.cmp(&b.sku));
    }

    pub fn remove_product(&mut self, id: ProductId) {
        self.products.retain(|p| p.id != id);
    }

    pub fn upsert_vendor(&mut self, vendor: Vendor) {
        self.vendors.retain(|v| v.id != vendor.id);
        self.vendors.push(vendor);
        self.vendors.sort_by_key(|v| v.id);
    }

    pub fn remove_vendor(&mut self, id: VendorId) {
        self.vendors.retain(|v| v.id != id);
    }
}

/// Sorted-list navigation by key. Works even if `current` was deleted.
fn browse<'a, T, K: Ord + Copy>(
    items: &'a [T],
    current: Option<K>,
    nav: Nav,
    key: impl Fn(&'a T) -> K,
) -> Option<&'a T> {
    match (nav, current) {
        (Nav::First, _) | (Nav::Next, None) => items.first(),
        (Nav::Last, _) | (Nav::Prev, None) => items.last(),
        (Nav::Next, Some(cur)) => items.iter().find(|i| key(i) > cur),
        (Nav::Prev, Some(cur)) => items.iter().rev().find(|i| key(i) < cur),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn browse_by_key() {
        let items = [1, 3, 5];
        assert_eq!(browse(&items, Some(3), Nav::Next, |i| *i), Some(&5));
        assert_eq!(browse(&items, Some(5), Nav::Next, |i| *i), None);
        assert_eq!(browse(&items, Some(4), Nav::Prev, |i| *i), Some(&3));
        assert_eq!(browse(&items, None, Nav::Next, |i| *i), Some(&1));
        assert_eq!(browse(&items, Some(3), Nav::Last, |i| *i), Some(&5));
    }
}
