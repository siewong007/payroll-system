import type { Messages } from '../en';

import { help } from './help';
import { zhTWCommon } from './common';
import { zhTWAuth } from './auth';
import { zhTWEmployees } from './employees';
import { zhTWAttendance } from './attendance';
import { zhTWPayroll } from './payroll';
import { zhTWApprovals } from './approvals';
import { zhTWAdmin } from './admin';
import { zhTWMerit } from './merit';
import { zhTWServerErrors } from './serverErrors';

const zhTW: Messages = {
  help,
  ...zhTWCommon,
  ...zhTWAuth,
  ...zhTWEmployees,
  ...zhTWAttendance,
  ...zhTWPayroll,
  ...zhTWApprovals,
  ...zhTWAdmin,
  ...zhTWMerit,
  ...zhTWServerErrors,
};

export default zhTW;
