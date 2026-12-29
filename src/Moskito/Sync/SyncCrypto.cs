using System.Security.Cryptography;

namespace Moskito.Sync;

/// <summary>Erreur de chiffrement/déchiffrement d'un blob de synchro.</summary>
public sealed class SyncCryptoException(string message, Exception? inner = null) : Exception(message, inner);

/// <summary>
/// Chiffrement côté client des blobs de synchro : AES-GCM 256 bits, clé dérivée
/// du secret de synchro par PBKDF2-SHA256 (100 000 itérations, sel aléatoire par
/// blob). Le serveur ne reçoit et ne stocke que ces paquets opaques.
/// Format du paquet : « MKSV1 » + sel (16) + nonce (12) + empreinte (16) + chiffré.
/// </summary>
public static class SyncCrypto
{
    private static readonly byte[] Magic = "MKSV1"u8.ToArray();
    private const int SaltSize = 16;
    private const int NonceSize = 12;
    private const int TagSize = 16;
    private const int KeySize = 32;
    private const int Iterations = 100_000;

    /// <summary>Chiffre un contenu ; chaque appel produit un paquet différent (sel/nonce aléatoires).</summary>
    public static byte[] Encrypt(byte[] plain, string secret)
    {
        ArgumentNullException.ThrowIfNull(plain);
        if (string.IsNullOrEmpty(secret))
            throw new ArgumentException("Le secret de synchro ne peut pas être vide.", nameof(secret));

        byte[] salt = RandomNumberGenerator.GetBytes(SaltSize);
        byte[] nonce = RandomNumberGenerator.GetBytes(NonceSize);
        byte[] key = Rfc2898DeriveBytes.Pbkdf2(secret, salt, Iterations, HashAlgorithmName.SHA256, KeySize);

        byte[] cipher = new byte[plain.Length];
        byte[] tag = new byte[TagSize];
        using (AesGcm aes = new(key, TagSize))
        {
            aes.Encrypt(nonce, plain, cipher, tag);
        }
        CryptographicOperations.ZeroMemory(key);

        byte[] packet = new byte[Magic.Length + SaltSize + NonceSize + TagSize + cipher.Length];
        Magic.CopyTo(packet, 0);
        salt.CopyTo(packet, Magic.Length);
        nonce.CopyTo(packet, Magic.Length + SaltSize);
        tag.CopyTo(packet, Magic.Length + SaltSize + NonceSize);
        cipher.CopyTo(packet, Magic.Length + SaltSize + NonceSize + TagSize);
        return packet;
    }

    /// <summary>
    /// Déchiffre un paquet. Lève <see cref="SyncCryptoException"/> si le secret est
    /// incorrect, si le paquet est tronqué ou altéré (empreinte GCM non conforme).
    /// </summary>
    public static byte[] Decrypt(byte[] packet, string secret)
    {
        ArgumentNullException.ThrowIfNull(packet);
        if (string.IsNullOrEmpty(secret))
            throw new ArgumentException("Le secret de synchro ne peut pas être vide.", nameof(secret));

        int header = Magic.Length + SaltSize + NonceSize + TagSize;
        if (packet.Length < header || !packet.AsSpan(0, Magic.Length).SequenceEqual(Magic))
            throw new SyncCryptoException("Paquet de synchro invalide (en-tête inconnu).");

        byte[] salt = packet.AsSpan(Magic.Length, SaltSize).ToArray();
        byte[] nonce = packet.AsSpan(Magic.Length + SaltSize, NonceSize).ToArray();
        byte[] tag = packet.AsSpan(Magic.Length + SaltSize + NonceSize, TagSize).ToArray();
        byte[] cipher = packet.AsSpan(header).ToArray();

        byte[] key = Rfc2898DeriveBytes.Pbkdf2(secret, salt, Iterations, HashAlgorithmName.SHA256, KeySize);
        byte[] plain = new byte[cipher.Length];
        try
        {
            using AesGcm aes = new(key, TagSize);
            aes.Decrypt(nonce, cipher, tag, plain);
            return plain;
        }
        catch (CryptographicException ex)
        {
            throw new SyncCryptoException("Déchiffrement impossible : secret de synchro incorrect ou paquet altéré.", ex);
        }
        finally
        {
            CryptographicOperations.ZeroMemory(key);
        }
    }
}
