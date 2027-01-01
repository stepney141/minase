import { setLanguage } from "@stepney141/minase-chushogi-ui/i18n";
import { detectLanguage } from "./shared/i18n";

setLanguage(detectLanguage(new URL(location.href).searchParams.get("lang"), navigator.languages));
