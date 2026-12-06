-- Phase 1: Code Setup (master reference data) & background_jobs active import index fix.
-- Version 1053 sits above 1052. Do not reuse a retired version.

-- 1. Fix background_jobs_one_active_employee_import from 1052 (`queued` -> `pending`)
DROP INDEX IF EXISTS public.background_jobs_one_active_employee_import;
CREATE UNIQUE INDEX background_jobs_one_active_employee_import
    ON public.background_jobs (company_id, (payload->>'session_id'))
    WHERE job_type = 'employee_import'
      AND status IN ('pending', 'running')
      AND payload->>'session_id' IS NOT NULL;

-- 2. Unified Code Setup: code_groups + code_items
CREATE TABLE public.code_groups (
    code character varying(50) NOT NULL,
    name character varying(120) NOT NULL,
    labels_i18n jsonb DEFAULT '{}'::jsonb NOT NULL,
    scope character varying(16) NOT NULL,
    is_user_editable boolean DEFAULT true NOT NULL,
    description text,
    sort_order integer DEFAULT 0 NOT NULL,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    CONSTRAINT code_groups_pkey PRIMARY KEY (code),
    CONSTRAINT code_groups_code_chk CHECK ((code)::text ~ '^[A-Z][A-Z0-9_]{1,49}$'::text),
    CONSTRAINT code_groups_name_not_blank CHECK (btrim((name)::text) <> ''::text),
    CONSTRAINT code_groups_scope_chk CHECK ((scope)::text IN ('system', 'company', 'hybrid')),
    CONSTRAINT code_groups_labels_i18n_obj_chk CHECK (jsonb_typeof(labels_i18n) = 'object'::text)
);

CREATE TABLE public.code_items (
    id uuid DEFAULT uuidv7() NOT NULL,
    company_id uuid,
    group_code character varying(50) NOT NULL,
    code character varying(64) NOT NULL,
    label character varying(150) NOT NULL,
    labels_i18n jsonb DEFAULT '{}'::jsonb NOT NULL,
    metadata jsonb DEFAULT '{}'::jsonb NOT NULL,
    sort_order integer DEFAULT 0 NOT NULL,
    is_system boolean DEFAULT false NOT NULL,
    is_active boolean DEFAULT true NOT NULL,
    effective_from date,
    effective_to date,
    created_by uuid,
    updated_by uuid,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    updated_at timestamp with time zone DEFAULT now() NOT NULL,
    CONSTRAINT code_items_pkey PRIMARY KEY (id),
    CONSTRAINT code_items_company_id_fkey FOREIGN KEY (company_id) REFERENCES public.companies(id) ON DELETE CASCADE,
    CONSTRAINT code_items_group_code_fkey FOREIGN KEY (group_code) REFERENCES public.code_groups(code) ON DELETE RESTRICT,
    CONSTRAINT code_items_created_by_fkey FOREIGN KEY (created_by) REFERENCES public.users(id) ON DELETE SET NULL,
    CONSTRAINT code_items_updated_by_fkey FOREIGN KEY (updated_by) REFERENCES public.users(id) ON DELETE SET NULL,
    CONSTRAINT code_items_code_chk CHECK (btrim((code)::text) <> ''::text AND (code)::text ~ '^[A-Za-z0-9][A-Za-z0-9._ /-]{0,63}$'::text),
    CONSTRAINT code_items_label_not_blank CHECK (btrim((label)::text) <> ''::text),
    CONSTRAINT code_items_labels_i18n_obj_chk CHECK (jsonb_typeof(labels_i18n) = 'object'::text),
    CONSTRAINT code_items_metadata_obj_chk CHECK (jsonb_typeof(metadata) = 'object'::text),
    CONSTRAINT code_items_effective_dates_chk CHECK (effective_to IS NULL OR effective_from IS NULL OR effective_to >= effective_from),
    CONSTRAINT code_items_id_company_group_key UNIQUE (id, company_id, group_code)
);

CREATE UNIQUE INDEX code_items_scope_group_code_key
    ON public.code_items (company_id, group_code, lower(btrim((code)::text))) NULLS NOT DISTINCT;

CREATE INDEX idx_code_items_group_lookup
    ON public.code_items (group_code, company_id, sort_order, label)
    WHERE is_active = true;

CREATE INDEX idx_code_items_company_group
    ON public.code_items (company_id, group_code)
    WHERE company_id IS NOT NULL;

CREATE TRIGGER code_items_company_immutable_trigger
    BEFORE UPDATE OF company_id ON public.code_items
    FOR EACH ROW EXECUTE FUNCTION public.enforce_immutable_company_id();

CREATE FUNCTION public.enforce_code_item_scope() RETURNS trigger
    LANGUAGE plpgsql
    SET search_path = pg_catalog, public, pg_temp
    AS $$
DECLARE
    v_scope text;
BEGIN
    SELECT scope INTO v_scope
    FROM public.code_groups
    WHERE code = NEW.group_code;

    IF v_scope IS NULL THEN
        RAISE EXCEPTION 'Unknown code group: %', NEW.group_code
            USING ERRCODE = '23503';
    END IF;

    IF v_scope = 'system' AND NEW.company_id IS NOT NULL THEN
        RAISE EXCEPTION 'System code group % cannot have company-scoped items', NEW.group_code
            USING ERRCODE = '23514', CONSTRAINT = 'code_items_scope_check';
    END IF;

    IF v_scope = 'company' AND NEW.company_id IS NULL THEN
        RAISE EXCEPTION 'Company code group % requires a non-null company_id', NEW.group_code
            USING ERRCODE = '23514', CONSTRAINT = 'code_items_scope_check';
    END IF;

    RETURN NEW;
END;
$$;

CREATE TRIGGER code_items_scope_trigger
    BEFORE INSERT OR UPDATE ON public.code_items
    FOR EACH ROW EXECUTE FUNCTION public.enforce_code_item_scope();

-- 3. Seed reference code groups
INSERT INTO public.code_groups (code, name, labels_i18n, scope, is_user_editable, description, sort_order) VALUES
    ('MY_BANK', 'Malaysian Banks', '{"ms":"Bank Malaysia","zh-CN":"马来西亚银行","zh-TW":"馬來西亞銀行"}'::jsonb, 'system', false, 'Malaysian participating banks with SWIFT BIC and IBG routing codes', 10),
    ('MY_STATE', 'Malaysian States', '{"ms":"Negeri Malaysia","zh-CN":"马来西亚州属","zh-TW":"馬來西亞州屬"}'::jsonb, 'system', false, 'Canonical Malaysian states and federal territories (ISO 3166-2:MY)', 20),
    ('BANK_ACCOUNT_TYPE', 'Bank Account Types', '{"ms":"Jenis Akaun Bank","zh-CN":"银行账户类型","zh-TW":"銀行帳戶類型"}'::jsonb, 'system', false, 'Supported employee bank account types', 30),
    ('LETTER_TYPE', 'Letter Types', '{"ms":"Jenis Surat","zh-CN":"信函类型","zh-TW":"信函類型"}'::jsonb, 'system', false, 'Supported HR letter and email template types', 40),
    ('DEPARTMENT', 'Departments', '{"ms":"Jabatan","zh-CN":"部门","zh-TW":"部門"}'::jsonb, 'company', true, 'Company departments shared across employee profiles and merit sheets', 50),
    ('DESIGNATION', 'Designations', '{"ms":"Jawatan","zh-CN":"职位","zh-TW":"職位"}'::jsonb, 'company', true, 'Job titles and designations', 60),
    ('BRANCH', 'Branches', '{"ms":"Cawangan","zh-CN":"分支机构","zh-TW":"分支機構"}'::jsonb, 'company', true, 'Company office or outlet branches', 70),
    ('COST_CENTRE', 'Cost Centres', '{"ms":"Pusat Kos","zh-CN":"成本中心","zh-TW":"成本中心"}'::jsonb, 'company', true, 'Accounting and payroll cost centres', 80),
    ('CLAIM_CATEGORY', 'Claim Categories', '{"ms":"Kategori Tuntutan","zh-CN":"报销类别","zh-TW":"報銷類別"}'::jsonb, 'company', true, 'Expense claim categories available to employees', 90),
    ('SALARY_GROUP', 'Salary Groups', '{"ms":"Kumpulan Gaji","zh-CN":"薪资组别","zh-TW":"薪資組別"}'::jsonb, 'company', true, 'Employee salary classification groups', 100),
    ('TEAM_TAG', 'Team Tags', '{"ms":"Tag Pasukan","zh-CN":"团队标签","zh-TW":"團隊標籤"}'::jsonb, 'hybrid', true, 'Visual tags for organizing teams', 110),
    ('RESIGNATION_REASON', 'Resignation Reasons', '{"ms":"Sebab Perletakan Jawatan","zh-CN":"离职原因","zh-TW":"離職原因"}'::jsonb, 'hybrid', true, 'Standardized offboarding and resignation reasons', 120)
ON CONFLICT (code) DO NOTHING;

-- 4. Seed system-wide code items (company_id = NULL)
INSERT INTO public.code_items (company_id, group_code, code, label, labels_i18n, metadata, sort_order, is_system) VALUES
    -- MY_BANK (19 Malaysian banks)
    (NULL, 'MY_BANK', 'MBB', 'Maybank', '{}'::jsonb, '{"swift_bic":"MBBEMYKL","ibg_code":"27"}'::jsonb, 10, true),
    (NULL, 'MY_BANK', 'CIMB', 'CIMB Bank', '{}'::jsonb, '{"swift_bic":"CIBBMYKL","ibg_code":"35"}'::jsonb, 20, true),
    (NULL, 'MY_BANK', 'PBB', 'Public Bank', '{}'::jsonb, '{"swift_bic":"PBBEMYKL","ibg_code":"33"}'::jsonb, 30, true),
    (NULL, 'MY_BANK', 'RHB', 'RHB Bank', '{}'::jsonb, '{"swift_bic":"RHBBMYKL","ibg_code":"18"}'::jsonb, 40, true),
    (NULL, 'MY_BANK', 'HLB', 'Hong Leong Bank', '{}'::jsonb, '{"swift_bic":"HLBBMYKL","ibg_code":"24"}'::jsonb, 50, true),
    (NULL, 'MY_BANK', 'AMB', 'AmBank', '{}'::jsonb, '{"swift_bic":"ARBKMYKL","ibg_code":"08"}'::jsonb, 60, true),
    (NULL, 'MY_BANK', 'BIMB', 'Bank Islam', '{}'::jsonb, '{"swift_bic":"BIMBMYKL","ibg_code":"45"}'::jsonb, 70, true),
    (NULL, 'MY_BANK', 'BKRM', 'Bank Rakyat', '{}'::jsonb, '{"swift_bic":"BKRMMYKL","ibg_code":"02"}'::jsonb, 80, true),
    (NULL, 'MY_BANK', 'ABMB', 'Alliance Bank', '{}'::jsonb, '{"swift_bic":"MFBBMYKL","ibg_code":"12"}'::jsonb, 90, true),
    (NULL, 'MY_BANK', 'AFFIN', 'Affin Bank', '{}'::jsonb, '{"swift_bic":"PHBMMYKL","ibg_code":"32"}'::jsonb, 100, true),
    (NULL, 'MY_BANK', 'BSN', 'BSN', '{}'::jsonb, '{"swift_bic":"BSNAMYK1","ibg_code":"10"}'::jsonb, 110, true),
    (NULL, 'MY_BANK', 'OCBC', 'OCBC Bank', '{}'::jsonb, '{"swift_bic":"OCBCMYKL","ibg_code":"29"}'::jsonb, 120, true),
    (NULL, 'MY_BANK', 'SCB', 'Standard Chartered', '{}'::jsonb, '{"swift_bic":"SCBLMYKX","ibg_code":"14"}'::jsonb, 130, true),
    (NULL, 'MY_BANK', 'HSBC', 'HSBC', '{}'::jsonb, '{"swift_bic":"HBMBMYKL","ibg_code":"22"}'::jsonb, 140, true),
    (NULL, 'MY_BANK', 'UOB', 'UOB', '{}'::jsonb, '{"swift_bic":"UOVBMYKL","ibg_code":"26"}'::jsonb, 150, true),
    (NULL, 'MY_BANK', 'AGRO', 'Agro Bank', '{}'::jsonb, '{"swift_bic":"AGOBMYKL","ibg_code":"49"}'::jsonb, 160, true),
    (NULL, 'MY_BANK', 'BMMB', 'Bank Muamalat', '{}'::jsonb, '{"swift_bic":"BMMBMYKL","ibg_code":"41"}'::jsonb, 170, true),
    (NULL, 'MY_BANK', 'MBSB', 'MBSB Bank', '{}'::jsonb, '{"swift_bic":"AFBQMYKL","ibg_code":"68"}'::jsonb, 180, true),
    (NULL, 'MY_BANK', 'ARBM', 'Al Rajhi Bank', '{}'::jsonb, '{"swift_bic":"RJHIMYKL","ibg_code":"53"}'::jsonb, 190, true),

    -- MY_STATE (16 Malaysian states and federal territories)
    (NULL, 'MY_STATE', 'MY-01', 'Johor', '{"ms":"Johor","zh-CN":"柔佛","zh-TW":"柔佛"}'::jsonb, '{"iso_code":"MY-01"}'::jsonb, 10, true),
    (NULL, 'MY_STATE', 'MY-02', 'Kedah', '{"ms":"Kedah","zh-CN":"吉打","zh-TW":"吉打"}'::jsonb, '{"iso_code":"MY-02"}'::jsonb, 20, true),
    (NULL, 'MY_STATE', 'MY-03', 'Kelantan', '{"ms":"Kelantan","zh-CN":"吉兰丹","zh-TW":"吉蘭丹"}'::jsonb, '{"iso_code":"MY-03"}'::jsonb, 30, true),
    (NULL, 'MY_STATE', 'MY-04', 'Melaka', '{"ms":"Melaka","zh-CN":"马六甲","zh-TW":"馬六甲"}'::jsonb, '{"iso_code":"MY-04"}'::jsonb, 40, true),
    (NULL, 'MY_STATE', 'MY-05', 'Negeri Sembilan', '{"ms":"Negeri Sembilan","zh-CN":"森美兰","zh-TW":"森美蘭"}'::jsonb, '{"iso_code":"MY-05"}'::jsonb, 50, true),
    (NULL, 'MY_STATE', 'MY-06', 'Pahang', '{"ms":"Pahang","zh-CN":"彭亨","zh-TW":"彭亨"}'::jsonb, '{"iso_code":"MY-06"}'::jsonb, 60, true),
    (NULL, 'MY_STATE', 'MY-08', 'Perak', '{"ms":"Perak","zh-CN":"霹雳","zh-TW":"霹靂"}'::jsonb, '{"iso_code":"MY-08"}'::jsonb, 70, true),
    (NULL, 'MY_STATE', 'MY-09', 'Perlis', '{"ms":"Perlis","zh-CN":"玻璃市","zh-TW":"玻璃市"}'::jsonb, '{"iso_code":"MY-09"}'::jsonb, 80, true),
    (NULL, 'MY_STATE', 'MY-07', 'Pulau Pinang', '{"ms":"Pulau Pinang","zh-CN":"槟城","zh-TW":"檳城"}'::jsonb, '{"iso_code":"MY-07"}'::jsonb, 90, true),
    (NULL, 'MY_STATE', 'MY-12', 'Sabah', '{"ms":"Sabah","zh-CN":"沙巴","zh-TW":"沙巴"}'::jsonb, '{"iso_code":"MY-12"}'::jsonb, 100, true),
    (NULL, 'MY_STATE', 'MY-13', 'Sarawak', '{"ms":"Sarawak","zh-CN":"砂拉越","zh-TW":"砂拉越"}'::jsonb, '{"iso_code":"MY-13"}'::jsonb, 110, true),
    (NULL, 'MY_STATE', 'MY-10', 'Selangor', '{"ms":"Selangor","zh-CN":"雪兰莪","zh-TW":"雪蘭莪"}'::jsonb, '{"iso_code":"MY-10"}'::jsonb, 120, true),
    (NULL, 'MY_STATE', 'MY-11', 'Terengganu', '{"ms":"Terengganu","zh-CN":"登嘉楼","zh-TW":"登嘉樓"}'::jsonb, '{"iso_code":"MY-11"}'::jsonb, 130, true),
    (NULL, 'MY_STATE', 'MY-14', 'W.P. Kuala Lumpur', '{"ms":"W.P. Kuala Lumpur","zh-CN":"吉隆坡联邦直辖区","zh-TW":"吉隆坡聯邦直轄區"}'::jsonb, '{"iso_code":"MY-14","aliases":["WP Kuala Lumpur"]}'::jsonb, 140, true),
    (NULL, 'MY_STATE', 'MY-15', 'W.P. Labuan', '{"ms":"W.P. Labuan","zh-CN":"纳闽联邦直辖区","zh-TW":"納閩聯邦直轄區"}'::jsonb, '{"iso_code":"MY-15","aliases":["WP Labuan"]}'::jsonb, 150, true),
    (NULL, 'MY_STATE', 'MY-16', 'W.P. Putrajaya', '{"ms":"W.P. Putrajaya","zh-CN":"布城联邦直辖区","zh-TW":"布城聯邦直轄區"}'::jsonb, '{"iso_code":"MY-16","aliases":["WP Putrajaya"]}'::jsonb, 160, true),

    -- BANK_ACCOUNT_TYPE
    (NULL, 'BANK_ACCOUNT_TYPE', 'savings', 'Savings', '{"ms":"Simpanan","zh-CN":"储蓄账户","zh-TW":"儲蓄帳戶"}'::jsonb, '{}'::jsonb, 10, true),
    (NULL, 'BANK_ACCOUNT_TYPE', 'current', 'Current', '{"ms":"Semasa","zh-CN":"往来账户","zh-TW":"支票帳戶"}'::jsonb, '{}'::jsonb, 20, true),

    -- LETTER_TYPE
    (NULL, 'LETTER_TYPE', 'general', 'General', '{"ms":"Umum","zh-CN":"常规信函","zh-TW":"一般信函"}'::jsonb, '{}'::jsonb, 10, true),
    (NULL, 'LETTER_TYPE', 'welcome', 'Welcome', '{"ms":"Selamat Datang","zh-CN":"欢迎信","zh-TW":"歡迎信"}'::jsonb, '{}'::jsonb, 20, true),
    (NULL, 'LETTER_TYPE', 'offer', 'Offer Letter', '{"ms":"Surat Tawaran","zh-CN":"录用通知书","zh-TW":"錄取通知書"}'::jsonb, '{}'::jsonb, 30, true),
    (NULL, 'LETTER_TYPE', 'appointment', 'Appointment Letter', '{"ms":"Surat Pelantikan","zh-CN":"委任状","zh-TW":"委任書"}'::jsonb, '{}'::jsonb, 40, true),
    (NULL, 'LETTER_TYPE', 'warning', 'Warning Letter', '{"ms":"Surat Amaran","zh-CN":"警告信","zh-TW":"警告信"}'::jsonb, '{}'::jsonb, 50, true),
    (NULL, 'LETTER_TYPE', 'termination', 'Termination Letter', '{"ms":"Surat Penamatan","zh-CN":"解聘通知书","zh-TW":"解聘通知書"}'::jsonb, '{}'::jsonb, 60, true),
    (NULL, 'LETTER_TYPE', 'promotion', 'Promotion Letter', '{"ms":"Surat Kenaikan Pangkat","zh-CN":"升职通知书","zh-TW":"升遷通知書"}'::jsonb, '{}'::jsonb, 70, true),

    -- TEAM_TAG (hybrid system defaults)
    (NULL, 'TEAM_TAG', 'general', 'General', '{"ms":"Umum","zh-CN":"通用","zh-TW":"通用"}'::jsonb, '{"color":"gray"}'::jsonb, 10, true),
    (NULL, 'TEAM_TAG', 'engineering', 'Engineering', '{"ms":"Kejuruteraan","zh-CN":"工程","zh-TW":"工程"}'::jsonb, '{"color":"blue"}'::jsonb, 20, true),
    (NULL, 'TEAM_TAG', 'sales', 'Sales', '{"ms":"Jualan","zh-CN":"销售","zh-TW":"銷售"}'::jsonb, '{"color":"green"}'::jsonb, 30, true),
    (NULL, 'TEAM_TAG', 'marketing', 'Marketing', '{"ms":"Pemasaran","zh-CN":"市场","zh-TW":"行銷"}'::jsonb, '{"color":"zinc"}'::jsonb, 40, true),
    (NULL, 'TEAM_TAG', 'support', 'Support', '{"ms":"Sokongan","zh-CN":"客服支持","zh-TW":"客服支援"}'::jsonb, '{"color":"orange"}'::jsonb, 50, true),
    (NULL, 'TEAM_TAG', 'corporate', 'Corporate', '{"ms":"Korporat","zh-CN":"企业管理","zh-TW":"企業管理"}'::jsonb, '{"color":"slate"}'::jsonb, 60, true),
    (NULL, 'TEAM_TAG', 'project', 'Project', '{"ms":"Projek","zh-CN":"项目","zh-TW":"專案"}'::jsonb, '{"color":"pink"}'::jsonb, 70, true),

    -- RESIGNATION_REASON (hybrid system defaults)
    (NULL, 'RESIGNATION_REASON', 'BETTER_OPPORTUNITY', 'Better career opportunity', '{"ms":"Peluang kerjaya lebih baik","zh-CN":"更好的职业机会","zh-TW":"更好的職涯機會"}'::jsonb, '{}'::jsonb, 10, true),
    (NULL, 'RESIGNATION_REASON', 'CAREER_CHANGE', 'Career change', '{"ms":"Pertukaran kerjaya","zh-CN":"职业转型","zh-TW":"職涯轉換"}'::jsonb, '{}'::jsonb, 20, true),
    (NULL, 'RESIGNATION_REASON', 'RELOCATION', 'Relocation', '{"ms":"Berpindah lokasi","zh-CN":"异地搬迁","zh-TW":"異地搬遷"}'::jsonb, '{}'::jsonb, 30, true),
    (NULL, 'RESIGNATION_REASON', 'FURTHER_STUDIES', 'Further studies', '{"ms":"Melanjutkan pelajaran","zh-CN":"继续深造","zh-TW":"繼續深造"}'::jsonb, '{}'::jsonb, 40, true),
    (NULL, 'RESIGNATION_REASON', 'PERSONAL_FAMILY', 'Personal or family reasons', '{"ms":"Sebab peribadi atau keluarga","zh-CN":"个人或家庭原因","zh-TW":"個人或家庭因素"}'::jsonb, '{}'::jsonb, 50, true),
    (NULL, 'RESIGNATION_REASON', 'RETIREMENT', 'Retirement', '{"ms":"Persaraan","zh-CN":"退休","zh-TW":"退休"}'::jsonb, '{}'::jsonb, 60, true),
    (NULL, 'RESIGNATION_REASON', 'CONTRACT_ENDED', 'End of contract', '{"ms":"Tamat kontrak","zh-CN":"合同期满","zh-TW":"合約期滿"}'::jsonb, '{}'::jsonb, 70, true),
    (NULL, 'RESIGNATION_REASON', 'OTHER', 'Other', '{"ms":"Lain-lain","zh-CN":"其他","zh-TW":"其他"}'::jsonb, '{}'::jsonb, 80, true)
ON CONFLICT DO NOTHING;

-- 5. Backfill company-scoped default CLAIM_CATEGORY and SALARY_GROUP for existing companies
INSERT INTO public.code_items (company_id, group_code, code, label, labels_i18n, sort_order, is_system)
SELECT c.id, 'CLAIM_CATEGORY', defaults.code, defaults.label, defaults.labels_i18n::jsonb, defaults.sort_order, true
FROM public.companies c
CROSS JOIN (VALUES
    ('TRANSPORT', 'Transport', '{"ms":"Pengangkutan","zh-CN":"交通费","zh-TW":"交通費"}', 10),
    ('MEALS', 'Meals', '{"ms":"Makanan","zh-CN":"膳食费","zh-TW":"膳食費"}', 20),
    ('ACCOMMODATION', 'Accommodation', '{"ms":"Penginapan","zh-CN":"住宿费","zh-TW":"住宿費"}', 30),
    ('OFFICE_EXPENSES', 'Office Expenses', '{"ms":"Perbelanjaan Pejabat","zh-CN":"办公费用","zh-TW":"辦公費用"}', 40),
    ('MEDICAL', 'Medical', '{"ms":"Perubatan","zh-CN":"医疗费","zh-TW":"醫療費"}', 50),
    ('TRAINING', 'Training', '{"ms":"Latihan","zh-CN":"培训费","zh-TW":"培訓費"}', 60),
    ('ENTERTAINMENT', 'Entertainment', '{"ms":"Keraian","zh-CN":"招待费","zh-TW":"交際費"}', 70),
    ('OTHER', 'Other', '{"ms":"Lain-lain","zh-CN":"其他","zh-TW":"其他"}', 80)
) AS defaults(code, label, labels_i18n, sort_order)
ON CONFLICT DO NOTHING;

INSERT INTO public.code_items (company_id, group_code, code, label, labels_i18n, sort_order, is_system)
SELECT c.id, 'SALARY_GROUP', 'standard', 'Standard', '{"ms":"Standard","zh-CN":"标准","zh-TW":"標準"}'::jsonb, 10, true
FROM public.companies c
ON CONFLICT DO NOTHING;

-- 6. Backfill distinct existing company values from employees, merit_items, and claims
WITH raw_values AS (
    SELECT company_id, 'DEPARTMENT'::varchar(50) AS group_code, btrim(department) AS label
    FROM public.employees
    WHERE deleted_at IS NULL AND department IS NOT NULL AND btrim(department) <> ''
    UNION
    SELECT company_id, 'DEPARTMENT'::varchar(50), btrim(department)
    FROM public.merit_items
    WHERE btrim(department) <> ''
    UNION
    SELECT company_id, 'DESIGNATION'::varchar(50), btrim(designation)
    FROM public.employees
    WHERE deleted_at IS NULL AND designation IS NOT NULL AND btrim(designation) <> ''
    UNION
    SELECT company_id, 'BRANCH'::varchar(50), btrim(branch)
    FROM public.employees
    WHERE deleted_at IS NULL AND branch IS NOT NULL AND btrim(branch) <> ''
    UNION
    SELECT company_id, 'COST_CENTRE'::varchar(50), btrim(cost_centre)
    FROM public.employees
    WHERE deleted_at IS NULL AND cost_centre IS NOT NULL AND btrim(cost_centre) <> ''
    UNION
    SELECT company_id, 'SALARY_GROUP'::varchar(50), btrim(salary_group)
    FROM public.employees
    WHERE deleted_at IS NULL AND salary_group IS NOT NULL AND btrim(salary_group) <> ''
    UNION
    SELECT company_id, 'CLAIM_CATEGORY'::varchar(50), btrim(category)
    FROM public.claims
    WHERE category IS NOT NULL AND btrim(category) <> ''
),
computed AS (
    SELECT
        company_id,
        group_code,
        COALESCE(
            NULLIF(LEFT(trim(BOTH '_' FROM regexp_replace(upper(label), '[^A-Za-z0-9]+', '_', 'g')), 64), ''),
            'CODE_' || substr(md5(label), 1, 12)
        ) AS code,
        LEFT(label, 150) AS label
    FROM raw_values
),
coded AS (
    SELECT DISTINCT ON (company_id, group_code, lower(code))
        company_id,
        group_code,
        code,
        label
    FROM computed
    ORDER BY company_id, group_code, lower(code), label
)
INSERT INTO public.code_items (company_id, group_code, code, label, sort_order, is_system)
SELECT c.company_id, c.group_code, c.code, c.label, 100, false
FROM coded c
WHERE NOT EXISTS (
    SELECT 1 FROM public.code_items existing
    WHERE existing.company_id = c.company_id
      AND existing.group_code = c.group_code
      AND lower(btrim(existing.label)) = lower(btrim(c.label))
)
ON CONFLICT DO NOTHING;

-- 7. Update provision_company_defaults to also seed default CLAIM_CATEGORY and SALARY_GROUP code items
CREATE OR REPLACE FUNCTION public.provision_company_defaults(p_company_id uuid, p_actor_id uuid DEFAULT NULL::uuid) RETURNS void
    LANGUAGE plpgsql
    SET search_path = pg_catalog, public, pg_temp
    AS $$
BEGIN
    IF NOT EXISTS (
        SELECT 1 FROM payroll_groups WHERE company_id = p_company_id
    ) THEN
        INSERT INTO payroll_groups (
            company_id, name, description, cutoff_day, payment_day, created_by, updated_by
        ) VALUES (
            p_company_id, 'Default', 'Default monthly payroll group', 25, 28,
            p_actor_id, p_actor_id
        )
        ON CONFLICT DO NOTHING;
    END IF;

    IF NOT EXISTS (
        SELECT 1 FROM leave_types WHERE company_id = p_company_id
    ) THEN
        INSERT INTO leave_types (
            company_id, name, description, default_days, is_paid, is_system
        ) VALUES
            (p_company_id, 'Annual Leave', 'Paid annual leave entitlement (EA 1955 s.60E)', 14, true, true),
            (p_company_id, 'Sick Leave', 'Paid outpatient sick leave (EA 1955 s.60F)', 14, true, true),
            (p_company_id, 'Hospitalisation Leave', 'Paid hospitalisation leave (EA 1955 s.60F)', 60, true, true),
            (p_company_id, 'Compassionate Leave', 'Bereavement / compassionate leave', 3, true, true),
            (p_company_id, 'Maternity Leave', 'Paid maternity leave (EA 1955 s.37 — 98 consecutive days)', 98, true, true),
            (p_company_id, 'Paternity Leave', 'Paid paternity leave (EA 1955 s.60FA — 7 consecutive days)', 7, true, true),
            (p_company_id, 'Marriage Leave', 'Leave for own marriage', 3, true, true),
            (p_company_id, 'Unpaid Leave', 'Unpaid leave', 365, false, true)
        ON CONFLICT (company_id, name) DO NOTHING;
    END IF;

    INSERT INTO working_day_config (company_id, day_of_week, is_working_day)
    VALUES
        (p_company_id, 0, false),
        (p_company_id, 1, true),
        (p_company_id, 2, true),
        (p_company_id, 3, true),
        (p_company_id, 4, true),
        (p_company_id, 5, true),
        (p_company_id, 6, false)
    ON CONFLICT (company_id, day_of_week) DO NOTHING;

    INSERT INTO company_work_schedules (
        company_id, name, start_time, end_time, grace_minutes,
        half_day_hours, timezone, is_default
    ) VALUES (
        p_company_id, 'Default', '09:00', '18:00', 15,
        4.0, 'Asia/Kuala_Lumpur', true
    )
    ON CONFLICT (company_id) WHERE is_default = true DO NOTHING;

    INSERT INTO company_settings (
        company_id, category, key, value, label, description
    )
    SELECT p_company_id, defaults.category, defaults.key,
           defaults.value::jsonb, defaults.label, defaults.description
    FROM (VALUES
        ('payroll', 'default_pay_day', '"28"', 'Default Pay Day', 'Day of month for salary payment (within 7 days of period end per EA 1955 s.19)'),
        ('payroll', 'default_cutoff_day', '"25"', 'Default Cutoff Day', 'Day of month for payroll cutoff'),
        ('payroll', 'overtime_multiplier_normal', '"1.5"', 'OT Multiplier (Normal)', 'Overtime rate multiplier for normal working days (EA 1955 s.60A(3))'),
        ('payroll', 'overtime_multiplier_rest', '"2.0"', 'OT Multiplier (Rest Day)', 'Overtime rate multiplier for rest days (EA 1955 s.60(3))'),
        ('payroll', 'overtime_multiplier_public', '"3.0"', 'OT Multiplier (Public Holiday)', 'Overtime rate multiplier for public holidays (EA 1955 s.60D(3))'),
        ('payroll', 'working_days_per_month', '"26"', 'Working Days Per Month', 'Divisor used to derive the ORP / hourly rate for overtime (EA 1955 s.60I)'),
        ('payroll', 'rounding_method', '"nearest"', 'Rounding Method', 'Salary calculation rounding method'),
        ('payroll', 'working_hours_per_day', '"9"', 'Working Hours Per Day', 'Office hours per day including rest time'),
        ('payroll', 'rest_time_minutes', '"60"', 'Rest Time (minutes)', 'Daily rest time'),
        ('payroll', 'effective_hours_per_day', '"8"', 'Effective Hours Per Day', 'Working hours after rest time (max 45h/week per EA 1955 s.60A(1))'),
        ('statutory', 'minimum_wage_monthly', '"1700"', 'Statutory Minimum Wage (RM)', 'Monthly minimum wage floor under Minimum Wages Order 2024 (P.U. (A) 376/2024)'),
        ('statutory', 'epf_employer_rate_below_60', '"13"', 'EPF Employer Rate (< 60)', 'Reference Part A employer rate percentage (<= RM5,000; 12% above RM5,000)'),
        ('statutory', 'epf_employer_rate_above_60', '"4"', 'EPF Employer Rate (>= 60 Citizen)', 'Reference Part E employer rate percentage for Malaysian citizens aged 60-74'),
        ('statutory', 'epf_foreign_worker_rate', '"2"', 'EPF Foreign Worker Rate (%)', 'Reference Part F rate (2% employee + 2% employer) under EPF Amendment Act 2025'),
        ('statutory', 'socso_enabled', 'true', 'SOCSO Enabled', 'Whether SOCSO (Act 4, RM6,000 ceiling) calculations are enabled'),
        ('statutory', 'eis_enabled', 'true', 'EIS Enabled', 'Whether EIS (Act 800, RM6,000 ceiling) calculations are enabled'),
        ('statutory', 'hrdf_enabled', 'false', 'HRDF Enabled', 'Whether HRD Corp levy (Act 612) tracking is enabled'),
        ('statutory', 'hrdf_rate', '"1"', 'HRDF Rate (%)', 'HRD Corp levy percentage (1% mandatory >=10 Malaysian employees; 0.5% optional 5-9)'),
        ('system', 'currency', '"MYR"', 'Currency', 'System currency code'),
        ('system', 'date_format', '"DD/MM/YYYY"', 'Date Format', 'Display date format'),
        ('system', 'financial_year_start_month', '"1"', 'Financial Year Start', 'Financial year start month'),
        ('system', 'payslip_template', '"default"', 'Payslip Template', 'Payslip template key'),
        ('notifications', 'email_payslip', 'true', 'Email Payslips', 'Email payslips after payroll approval'),
        ('notifications', 'expiry_alert_days', '"30"', 'Document Expiry Alert (days)', 'Document expiry warning window'),
        ('notifications', 'probation_alert_days', '"14"', 'Probation End Alert (days)', 'Probation warning window'),
        ('email', 'auto_welcome_email', 'true', 'Auto Welcome Email', 'Email an employee after account creation')
    ) AS defaults(category, key, value, label, description)
    ON CONFLICT (company_id, category, key) DO NOTHING;

    INSERT INTO code_items (company_id, group_code, code, label, labels_i18n, sort_order, is_system)
    SELECT p_company_id, 'CLAIM_CATEGORY', defaults.code, defaults.label, defaults.labels_i18n::jsonb, defaults.sort_order, true
    FROM (VALUES
        ('TRANSPORT', 'Transport', '{"ms":"Pengangkutan","zh-CN":"交通费","zh-TW":"交通費"}', 10),
        ('MEALS', 'Meals', '{"ms":"Makanan","zh-CN":"膳食费","zh-TW":"膳食費"}', 20),
        ('ACCOMMODATION', 'Accommodation', '{"ms":"Penginapan","zh-CN":"住宿费","zh-TW":"住宿費"}', 30),
        ('OFFICE_EXPENSES', 'Office Expenses', '{"ms":"Perbelanjaan Pejabat","zh-CN":"办公费用","zh-TW":"辦公費用"}', 40),
        ('MEDICAL', 'Medical', '{"ms":"Perubatan","zh-CN":"医疗费","zh-TW":"醫療費"}', 50),
        ('TRAINING', 'Training', '{"ms":"Latihan","zh-CN":"培训费","zh-TW":"培訓費"}', 60),
        ('ENTERTAINMENT', 'Entertainment', '{"ms":"Keraian","zh-CN":"招待费","zh-TW":"交際費"}', 70),
        ('OTHER', 'Other', '{"ms":"Lain-lain","zh-CN":"其他","zh-TW":"其他"}', 80)
    ) AS defaults(code, label, labels_i18n, sort_order)
    ON CONFLICT DO NOTHING;

    INSERT INTO code_items (company_id, group_code, code, label, labels_i18n, sort_order, is_system)
    VALUES (
        p_company_id, 'SALARY_GROUP', 'standard', 'Standard',
        '{"ms":"Standard","zh-CN":"标准","zh-TW":"標準"}'::jsonb, 10, true
    )
    ON CONFLICT DO NOTHING;
END
$$;
