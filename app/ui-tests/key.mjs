// 시험용 홈페이지의 서명 키. 시험용 빌드만 이 공개키를 믿는다 (배포하는 앱은 engine/site.pub)
// 바로 실행하면 앱에 넣을 공개키를 출력
import { createPrivateKey, sign } from 'node:crypto';
import { pathToFileURL } from 'node:url';

const jwk = { kty: 'EC', crv: 'P-256', d: 'BwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwc', x: 'HhhTL9R1TALzBB2cdc6zO4P_2BrHzk_ogsyxyYvFiW4', y: 'pGwxHE4v9A3ZajZT5uRURdMt_khuztdcepDGoYiBwKM' };
const key = createPrivateKey({ key: jwk, format: 'jwk' });

export const signed = (pass) => ({ pass, sign: sign('sha256', Buffer.from(pass), key).toString('hex') });

if (import.meta.url === pathToFileURL(process.argv[1]).href) {
	console.log('04' + Buffer.from(jwk.x, 'base64url').toString('hex') + Buffer.from(jwk.y, 'base64url').toString('hex'));
}
