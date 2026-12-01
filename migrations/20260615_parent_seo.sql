ALTER TABLE parent_products ADD COLUMN IF NOT EXISTS seo_title TEXT DEFAULT '';
ALTER TABLE parent_products ADD COLUMN IF NOT EXISTS seo_description TEXT DEFAULT '';
ALTER TABLE parent_products ADD COLUMN IF NOT EXISTS seo_keywords TEXT DEFAULT '';