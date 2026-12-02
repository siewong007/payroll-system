import type { Messages } from '../en';

import { help } from './help';
import { zhCNCommon } from './common';
import { zhCNAuth } from './auth';
import { zhCNEmployees } from './employees';
import { zhCNAttendance } from './attendance';
import { zhCNPayroll } from './payroll';
import { zhCNApprovals } from './approvals';
import { zhCNAdmin } from './admin';
import { zhCNMerit } from './merit';
import { zhCNServerErrors } from './serverErrors';

const zhCN: Messages = {
  help,
  ...zhCNCommon,
  ...zhCNAuth,
  ...zhCNEmployees,
  ...zhCNAttendance,
  ...zhCNPayroll,
  ...zhCNApprovals,
  ...zhCNAdmin,
  ...zhCNMerit,
  ...zhCNServerErrors,
};

export default zhCN;
