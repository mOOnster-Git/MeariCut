<?php

namespace Rhymix\Modules\Moonster_mearicut\Models;

use ModuleController;
use ModuleModel;
use Rhymix\Framework\Security;

/**
 * 사용 허가에 하는 전자서명 (ECDSA P-256). 앱에는 공개키가 들어 있어, 허가 파일을 PC 에서 지어낼 수 없다
 *
 * 키는 설치할 때 한 번만 만든다. 바꾸면 이미 설치된 앱이 모두 잠기므로 설정 저장과 섞이지 않게 따로 둔다.
 * 라이믹스가 openssl 을 반드시 쓰므로 sodium 이 없는 서버에서도 된다
 */
class Sign
{
	const STORE = 'moonster_mearicut_sign';

	public static function hasKey(): bool
	{
		return self::publicKey() !== '';
	}

	/** 앱에 넣을 공개키 (04 + x + y, 16진수 130자). 없으면 '' */
	public static function publicKey(): string
	{
		return (string)(self::_stored()->public ?? '');
	}

	public static function createKey(): \BaseObject
	{
		if (self::hasKey())
		{
			return new \BaseObject;
		}
		$key = openssl_pkey_new(['private_key_type' => \OPENSSL_KEYTYPE_EC, 'curve_name' => 'prime256v1']);
		$details = $key ? openssl_pkey_get_details($key) : false;
		if (!$details || !openssl_pkey_export($key, $pem))
		{
			return new \BaseObject(-1, 'moonster_mearicut.msg_no_sign_key');
		}
		$store = new \stdClass;
		$store->private = Security::encrypt($pem);
		$store->public = '04' . bin2hex(str_pad($details['ec']['x'], 32, "\0", \STR_PAD_LEFT) . str_pad($details['ec']['y'], 32, "\0", \STR_PAD_LEFT));
		return ModuleController::getInstance()->insertModuleConfig(self::STORE, $store);
	}

	/** @return string 16진수 서명(DER), 서명할 수 없으면 '' */
	public static function sign(string $text): string
	{
		$pem = Security::decrypt((string)(self::_stored()->private ?? ''));
		return $pem && openssl_sign($text, $signature, $pem, \OPENSSL_ALGO_SHA256) ? bin2hex($signature) : '';
	}

	private static function _stored(): object
	{
		return ModuleModel::getModuleConfig(self::STORE) ?: new \stdClass;
	}
}
